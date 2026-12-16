# Game: controls

## Controls

The original's default keys (`notes/manual/controls.md`, `notes/observed/ui/stations.md`) are
kept where the function exists. F1 shows the data's help page (`ui/screens.md`, "Help page"):
`Help` is one command listed in ten contexts, and each context OpenSH has opens the page
(none is left in `keymap::UNHANDLED`); the contact dialog alone swallows it (observed: no key
works until a line is clicked).

**The data's own keys** (`opensh_present::keymap`, re-exported as `opensh::keymap`; the files read as bindings by `opensh_app::keys`): the game reads the data set's keyboard command file
(`Cfg/Commands_<language>.cfg`, `notes/content/rules/commands.md`) into one table, command to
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
scrolling back climbs as it backs away (the observer). **Mouse look (never inverted):** in every look and orbit view (external, ship and
free cameras, bridge, binoculars, UZO, both periscopes, the deck and flak guns and a gun
laid by hand, the rooms' eye points and free camera, the viewer's orbit and fly cameras) a
held-button drag turns the view the way the mouse moves: left turns the view left, right
turns it right, up looks up, down looks down. An orbit camera swings its eye so the view pans
that way (a drag down lifts the eye over the target to look down at it). The arrow keys at an
optic turn it the same way. There is no invert option. One place does the sign: `view::drag_turn` (first-person views and the laid
gun), `Orbit::drag` and `FlyCamera::drag` (`opensh-render::camera`). **The cursor during a
drag (the observer):** once the mouse moves with the button down the cursor disappears and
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
`window.rs`). **Pack keys bound to what OpenSH does:** the radar page on `Radar_view` /
`Toggle_radar_view` (the packs' R, which also starts a sweep), `Radar_one_sweep`,
`Radar_continuous_sweep`, `Radar_turn_off`, `Rise_snorkel`, `Lower_snorkel`, `Deploy_decoys`,
GWX's `Rise_UZO` / `Lower_whole_UZO` (Shift+U the UZO view, Ctrl+U back to the bridge; *ours*),
OAE's UZO keys on its watch-officer commands (the profile's `[KEYS] Aliases`, ADR 0019), the
gun orders `DGuns_*` / `AAGuns_*` `Fire_at_will`, `Hold_fire`, `Update_target` (OAE Ctrl+L,
Ctrl+K, Shift+K), `Report_depth_under_keel` / GWX's `Get_depth_under_sub_keel` (Ctrl+C),
`Send_weather_report`, GWX's `WP_Solution_to_target` (Ctrl+L), and the packs'
`Time_compr_normal` (Enter: time compression ×1), the packs' `Rise_whole_obs_periscope` /
`Lower_whole_obs_periscope` (Shift+O / Ctrl+O: the observation periscope all the way up or
down), `Toggle_TDC_autoupdate` (OAE Ctrl+T; stock and GWX have no key: the TDC page's input
switch, `Action::TdcAutoUpdate` → `TdcCommand::ManualInput`, `simulation/tdc.md`), GWX's `Request_New_grid` (no key in its
file, Shift+M commented out; OAE's Shift+M, below). **The packs' fixed keys** (keys the
packs' patched game handles outside their keyboard files; the profile's `[KEYS] Fixed`, put
on the command where the file gives it no key, so the controls page lists them and
`keys.ini` moves them): OAE Shift+M `Request_New_grid` (its help file: "New GRID request")
and Shift+N `Toggle_minimum_compression`, GWX Shift+N (the compression minimum,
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
4919 "Following contact …", then 4920 "… now on Bearing …" when the followed contact's bearing
has moved 5° or its speed or aspect word changed, at most once a game minute, and 4921 "… lost
on Bearing …" once it is no longer held: *our choice*, `open-values.md`); the nearest is the
one with the nearest range word, then the shortest distance. The order is not saved.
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
library camera's `Optical.ZoomLevels` (`data/Library/Cameras.dat`,
`notes/formats/controllers/dat-cameras.md`): `Cam_zoom_cycle` (Tab) the next level, back to
the first after the last; `Cam_zoom_in` / `Cam_zoom_out` (OAE Ctrl+= / Ctrl+-; no key in
stock and GWX, whose file comments them out) one level in or out, held at the ends;
`Cam_wheel_zoom` (the wheel) the same. The periscopes, the UZO and the binoculars have their
optic's low and high power (stock attack periscope 1.5× / 6×, observation 1× / 4×, as
the manual's reticle table and the observed periscope; on the bridge the high power is the
binoculars, as Tab and the wheel did before); the guns their levels (the deck gun above the
first: its sight); the ship camera (`_Dummy_Cam_ObjectView`, camera 14: our reading of the
camera that rides and orbits a unit) the packs' 1, 2, 3, 4× (narrowing the Graphics page's
field), none in stock (the wheel there does nothing, observed); the rooms OpenSH's own
steps 1, 1.75, 3×. The external and free cameras have no levels in any set (the wheel
moves them). **The main block's `+` / `-`** (stock and both packs: `Heading_to_view`,
`View_to_heading`): `=` orders the course to the view's compass bearing
(`Action::CourseToView`, the navigator stops following a plotted course as for any helm
order), `-` turns the view along the boat's heading (a first-person view over the bow, the
ship camera from astern, the external and free cameras along the heading); they replace
OpenSH's former `=` / `-` time compression. **`;`** (`Snorkel_depth`, a crew order, string
1033 "Snorkel depth"): the snorkel raised and the boat to its depth (`Command::Snorkel`).
**Commands with no key in any set** that do what OpenSH already does (the controls page
lists them for binding): `Maintain_current_depth`, `Navigation_map`, `Attack_map`,
`Captain_log`, `Radio_messages`, `Free_camera`, `Open_torpedo_tube`, `Close_torpedo_tube`,
`WP_Fire_torpedo` as their stock-keyed twins; `Rig_for_silent_running` /
`Secure_from_silent_running`, `Stop_periscope` / `Stop_obs_periscope`, `Activate_radar` /
`Deactivate_radar`, `Man_the_deck_gun`, `Man_the_flak_gun`, `Man_the_deck_and_flak_guns`,
`Knuckle_*` and `Double_knuckle_*` (hard over, as the chief's menu), `Lock_target` /
`Unlock_target`, `Select_tube_1`..`6`, `WP_Target_nearest_*` / `WP_Target_recommended`
(the weapons officer's solution), `WA_Target_nearest_*` / `WA_Target_recommended` (the
watch officer's menu entries: lock and send), `Send_contact_report`, `Send_patrol_report`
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
meaning (quick save and load, Shift+R radar, mute, ...). **Overrides:** `keys.ini` in the folder
of the settings file, lines `Command=Key, Key` (command names as in the data, any case; keys
`F5`, `Shift+F9`, `Ctrl+PageUp`, `A`, `Numpad4`, `Comma`..., `Mouse+Left` only while the mouse
is captured, `NoMouse+Left` only while it is not; an empty list unbinds; a listed command's keys
replace the set's; `;` comments). The options' **Controls** page writes it
(`ui/screens.md`): every command OpenSH implements with its keys; a command's other lines and
comments in the file stay. **Print Screen** writes a PNG of the frame under
`$OPENSH_BUILD/screenshots/` (else `tools/local/screenshots/`); the data has no screenshot
command and binds no Print Screen. **OpenSH's own commands** (no set's file has them):
the chief engineer's supply reports, the questions of his report dials (`SupplyReport`,
`GameOp::EngineerReport`): `Report_fuel_level` Ctrl+Shift+F, `Report_co2_level`
Ctrl+Shift+O, `Report_compressed_air_level` Ctrl+Shift+A (chords no set binds;
`keys.ini` moves them like any command; a set's own command on the same chord wins).
**Unkeyed camera commands** (no key in any set; the controls page binds them,
`game/event-camera.md`): `Activate_event_cam` (the event camera on the newest running
torpedo, again the next older one), `Deactivate_event_cam` / `Try_deactivate_event_cam`
(closed, as `/`), `Remote_camera` (the remote camera riding the player's newest weapon in
flight; `,` / `.` there step between the weapons; refused with "No external view"),
`Replay_camera` (in a replay played back only, the data's `Replay` context: the ship
camera on the next ship or boat afloat, the player's first; `game/replays.md`).
**The last keyed commands** (the packs' documents name them, ADR 0020): `Focus_on_event_cam`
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
meters!" (string 4616: the nearest ship or boat held in sight, true bearing, the range
rounded as the set's officers round it) or "No visual contact!" (4617; also while dived:
the packs' documents give the report on the surface); no voice line in the data. OAE's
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
Enter gives the order as a drag of that dial does (*ours*: the original sets them by the
dial only). `Report_nearest_radio_contact`: the radio man's "Report contacts" (stock's
nearest radio contact heard, `campaign/careers.md`). `Camera_on_unit`: the ship camera on
the TDC's locked target, else on the external camera's unit, else on the boat (with "No
external view" only the boat). `Cam_tight_toggle`: the ship camera between riding with the
ship's heading (as it starts) and holding its compass bearing while the ship turns (*our
reading* of "tight"; the picture stays put at the switch). `Radio_room_free_camera` /
`Conning_tower_free_camera`: the free camera of the radio room / conning tower (the camera
library's `_Dummy_Cam_FreeRadioRoom` / `FreeConningTower` movement), starting at the room's
eye (cameras 8 / 15). `Final_page`: the mission's debriefing page (`Page final`) over the
paused game, Continue back. `Choose_destination_point`: the navigator's "Plot course".
**Console** (`Console`, Scroll Lock in every set): the layout's `Page Console` (a text over
the top half, a one-line edit box, its backdrop) over the game; the data has the page and
the key, nothing of what the console does, so its commands are OpenSH's own: `help`,
`commands` (the key table's commands by name), `time <n>` (time compression, within the
usual limits), `clear`, or any command of the key table by its data name (`Crash_dive`,
`Set_course`, ...), done as its key does; Enter runs the line, Escape or Scroll Lock closes
the console (its lines: our string table 90829–90831). Left without a function, each with
its reason in `keymap::UNHANDLED`: the multiplayer pages `Net_Final_page`,
`Net_Spectator_page`; `Museum_camera` (the museum's own camera); `Watch_view` (the data names a WATCH
page and a camera dummy, nothing of what it shows); the observation periscope's Insert /
Delete (`Rise_obs_periscope` / `Lower_obs_periscope`: OpenSH's torpedo speed and periscope
stop stay there, the observer's decision); `Fire_gun` (Space: with a gun in the player's
hand OpenSH's own Fire, above) and `Cam_wheel_zoom` (the wheel: OpenSH's zoom handling).

| Key | Action | Original key? |
|-----|--------|---------------|
| `` ` `` | all stop | yes |
| `1`–`5` | ahead slow, 1/3, standard, full, flank | yes |
| `6`, `7`, `8`, `9` | slow, half, full, emergency astern | yes |
| Up / Down | telegraph one step ahead / astern; in an optic: tilt the view up / down while held (as Left / Right there) | new (the data's `To_up` / `To_down` in an optic) |
| `[` / `]` / `'` | hard to port / starboard, amidships | yes |
| Left / Right (Shift) | ordered course −/+10° (1°); in the open manual: page | new |
| Arrows in an optic (Shift fast, Ctrl slow) | turn (left / right) and tilt (up / down) the periscope, UZO or binoculars while held: 0.175 rad/s of the unmagnified field, divided by the power (the picture moves alike at every power), Shift 4×, Ctrl a fifth (rates *ours*: the data has the commands, no rates; `KeyMap::optic_turn`, `View::turn_optic`); not while a map, the manual, the stadimeter or the crew screen is open | yes (the data's `To_left` / `To_right` / `To_up` / `To_down` and their `_fast` / `_slow`, repeat while held, at both periscopes) |
| `S` | surface | yes |
| `E` | blow ballast (emergency surface, the original's key help): `Command::BlowBallast`, the HP blow at once and up at about 15° until the bow breaks ("Blow ballast", text 1034) | yes |
| `P` | periscope depth (the class's `PeriscopeDepth`; 11 m if the class has none) | yes |
| `D` / Shift+`D` | 10 m deeper / shallower | `D` = dive in the original |
| `A` | maintain current depth | yes |
| `C` | crash dive | yes |
| Enter | fire the selected tube (or the salvo) along the TDC's solution; while measuring: accept the stadimeter | yes |
| `Y` / Shift+`Y` / Ctrl+`Y` | next tube / next bow tube / next stern tube (wraps; the lamps also select by click) | yes ("cycle tubes"; the data's `Cycle_fore_torp_tube`, `Cycle_aft_torp_tube`) |
| `Q` / `W` | open / close the selected tube's door, every tube of the salvo selection (the weapons officer reports it). Only a loaded tube opens ("Tube N empty, sir!" / "Tube N loading, sir!" otherwise); a tube opened in advance fires at once, a shut one is opened by the fire key first ("Opening tube N!", the shot leaves when the door is open; every torpedo `.sim` has `auto_open`); after a shot the door shuts by itself | yes (the data's `Open_sel_torpedo_tube`, `Close_sel_torpedo_tube`) |
| `I` | weapons screen (again or Esc: close; the weapons officer's "Weapons" order opens it too) | yes (`Weapons_mng`) |
| Home / End | torpedo running depth ±1 m (1–25 m) | new |
| Insert | next torpedo speed setting | new |
| `L` | lock the TDC on the contact nearest the crosshair inside the optic's field (external view: the nearest contact, camera turned to it); again: unlock | yes ("lock view to target") |
| `N` | recognition manual (Left/Right page, Space identify, `N`/Esc close) | yes (manual p. 17; p. 39 says `M`) |
| F2 / F3 / F4 | command room (the boat's interior, camera 3) / attack periscope / bridge view (surfaced only, see "Deck stations" below) | yes |
| Shift+F2 | the command room's free camera (`Command_room_free_camera`): starts aft of the periscope column looking forward; the data's free-camera keys fly it through the room (Up/Down or numpad 8/2 forward/back along the view, Left/Right or numpad 4/6 turn, Ctrl+Left/Right or Left/Right while dragging strafe, Home/End or numpad 7/1 up/down, numpad 9/3 look up/down, Shift fast), mouse drag looks round, wheel and Tab zoom; it stays inside the room | yes (observed in the original stock game; moving and zooming: the observer, 2026-12-13) |
| F9 | radio room (camera 8) | yes |
| `H` (the data's `Toggle_hydrophone_view`) | the sound station: the radio room's eye point at the hydrophone (camera 22, `Hydrophone_view`); again: back to the radio room's view (the data's `GoBack`). While there (no map, page or crew screen over it) the player listens himself (`opensh::hydrophone`, "Hydrophone station" in `game/sound.md`): Left / Right turn the dial 1° (Shift: 10°), the wheel 2° a notch (Shift+wheel: the volume; OAE's `Sonar_rotate` and `Change_hydrophone_volume` are the wheel), a drag on the dial or its hand wheel turns it (0.5° a pixel, right or up clockwise), on the volume knob sets the volume; the room's dials follow. The interior page's notepad (`Page interior`, `Bloc notes`) shows the dial's bearing (relative, three digits) and a contact type (`Next type`: Unknown, Warship, Merchant, Submarine, strings 820–823); `Accept` plots the bearing from the boat on the maps as a dashed 10 km line with the type's word (a map drawing, erasable, saved). Meanwhile the sound man's automatic contact reports pause (`EventLog::set_player_listening`; his alarms go on) and resume when the player leaves. Steps, drag rates and the plot are *ours* | yes (key, eye point, layout; the controls' behaviour in the original not observed) |
| Mouse drag / wheel / Tab in a room | look round inside the eye point's limits (the free camera: all round) / zoom (no move) / zoom steps 1, 1.75, 3× | yes (the observer, 2026-12-13) |
| F12 | free camera (below); F12 again in the free camera brings it back above the player's boat (*ours*, the observer's request); with the realism option "No external view" the ship camera on the boat instead (*our reading* of the option's text: only cameras tied to the boat) | yes |
| `,` in the free camera / in the ship camera | the ship camera on the boat, starting on its starboard beam, bow to the right / the ship camera on the next live ship or boat, again on its starboard beam (`View::ship_on`); with "No external view" `,` and `.` do nothing | yes (observed: start side and stepping) |
| `O` / `U` / `B` | observation periscope / UZO / bridge binoculars (UZO and binoculars surfaced only) | yes |
| Mouse on the UZO in the bridge view (F4, not the binoculars) | the data's hover cursor (`Highlight` of `Menu/MouseCurs/Mouse.cfg`; the system's hand without it); a left click (press and release at most 4 px apart, *ours*; farther is a drag that looks round) switches to the UZO station as `U` does. The clickable object is the tower's own: the `Focusable3DObj` of the fitted tower's `.cam` with the command `UZO camera`, on the UZO's mesh node (`opensh::bridge_pick`; a tower without one in the data: the UZO's own bounds, *ours*, `documentation/game/interiors.md`), picked by a ray from the eye through the mouse against the node's bounds on the hull's current pose | yes (the observer, 2026-12-13; the data's clickable object) |
| Mouse on a room's clickable object (F2, F9, Shift+F2 and the eye points they lead to) | the data's hover cursor as on the bridge, and the object's tooltip text in the HUD's tooltip strip above the officers (also over the gauges, which have a tooltip only; *ours*: where the original shows it is not observed); a left click does what the object's command leads to: a station (the maps, crew screen, captain's log, periscopes, bridge, the other room), another eye point of the rooms (the command room's aft spot, the conning tower and its periscope, the captain's bunk; the packs' station views), the officer's orders, the recognition manual, a tube's door open / closed (the close-ups' tube switches), the radio room's radar switches (on/off, sweep/focus, range, turn the beam 10° left / right, *ours*) and ping, or the command's key (the firing lever, the TDC's auto update, the echo sounder, the periscope up / down). The hydrophone's turning buttons (type 2's `Sonar_rotate_left` / `_right`, GWX's `Sonar_rotate`) turn the sound station's dial 10° (*ours*); at the hydrophone's eye point its dial, hand wheel and volume knob turn by a drag (below). Only the objects the eye point's camera lists; at the free camera all. The eye points' commands (`Interior_aft_camera`, `Conning_tower_camera`, …) and the radio room's switches have no key in any set: bind them on the remapping page. Picked by a ray from the room's camera (`opensh::room_pick`, `documentation/game/interiors.md`, "Clickable objects") | yes (the data's clickable objects; their behaviour in the original not observed: the bridge's) |
| Mouse on the TDC panel | notepad, stadimeter, clock, send, reset, TDC dials, tubes, LOCK, FIRE (Shift: coarse steps) | the original's station panels are mouse-driven |
| F5 / F6 | navigation map / attack map (again: close); map keys and Ctrl+key tools in "Maps" | yes (F6 is the TDC station there, whose chart is the attack map) |
| Tab, wheel | zoom: the camera's next level (Tab, wrapping) / one level in or out (wheel; OAE also Ctrl+= / Ctrl+-), see "Camera zoom" above | yes (the data's `Cam_zoom_cycle`, `Cam_wheel_zoom`, `Cam_zoom_in`, `Cam_zoom_out`) |
| `=` / `-` (main block) | course to the view's bearing / the view along the boat's heading | yes (the data's `Heading_to_view`, `View_to_heading`) |
| `;` | snorkel depth (snorkel up) | yes (the data's `Snorkel_depth`) |
| `,` / `.` | previous / next unit (external camera); in the remote camera the previous / next weapon in flight | yes (the remote camera's: *ours*) |
| `V` | the event camera's picture over the whole screen and back (at the guns: next ammunition) | yes (the data's `Focus_on_event_cam`) |
| Numpad 0 (packs) | back to the station shown before | yes (the packs' `Go_back_to_prev_cam`) |
| OAE Shift+`E` / Ctrl+`E` | recharge / standard propulsion | yes (the pack's `Propulsion_recharge` / `_standard`) |
| OAE Ctrl+`W` / Ctrl+`Q` | the weather report / the nearest visual contact | yes (the pack's `Report_weather`, `Report_nearest_visual_contact`) |
| GWX Shift+`L` | the weapons officer identifies the target | yes (the pack's `WP_Identify_target`) |
| `Z` | silent running on / off | yes |
| Shift+`H` | active sonar ping along the view bearing; a boat without an active sonar (`PlayerView::sonar_fitted`) sends nothing and the sound man answers "sonar off" (the data's line and voice, as his menu's sonar orders) | new |
| `R` | the radar page: a heading-up scope over the 3D view (the data's `Radar_view`; the data has no layout for it, only the radio room's view; `opensh::radar_page`): rings at quarters of the range, the beam, the echoes; `Esc` closes | new |
| Ctrl+`R` | on the radar page, the next range scale (the data's `Radar_toggle_range`, no key in any set; the set's range, a half, a quarter: *guess*) | new |
| Shift+`R` | radar on / off (the data binds no key to `Radar_toggle_on_off`; ours); the HUD line shows the set, its contacts, the warning receiver's state (no bearing) and the decoys left | new |
| Ctrl+`J` | deploy a sonar decoy (the data's `Deploy_decoys`); "Deploying decoys!" (chief, voice), "Decoys not available!" when none is fitted or left | yes (`Commands_en.cfg`) |
| F7 | crew and damage screen (below; again or Esc: close) | yes (crew management) |
| Shift+F12 | debug marker poles on / off | new |
| Scroll Lock | the console (above) | yes (the data's `Console`; the console's commands are ours) |
| Shift+F5 / Shift+F9 | quick save / quick load (`saves/quicksave.patrol`; "Saving and loading") | new (the original has no quick keys; Shift+F5 and Shift+F9 are unbound in the command tables of all three sets) |
| Ctrl+F9 | with `--debug`: the debug panel of weather and time on / off; its keys: `debug-panel.md` | new (F9 and Shift+F9 are bound or ours; Ctrl+F9 is unbound in the command tables of all three sets) |
| Ctrl+Shift+F12 | performance overlay on / off (also in the menus) | new (F12, Ctrl+F12 and Shift+F12 are bound in the command tables of all three sets, Ctrl+Shift+F12 in none) |
| Numpad `+`/`−` | time compression up / down (above ×32 only on the navigation map) | yes |
| Shift+`N` | OAE and GWX: the time-compression minimum (×128) on / off: contacts and the contact dialog no longer drop compression below it on the navigation map (`simulation/attention.md`); not in the data's command file (fixed key) | the packs' patch key |
| Backspace or Pause | pause | yes (Backspace) |
| `\` or Numpad `*` | sound off / on (message in the log) | new (both keys are unbound in the stock command table, `notes/content/rules/commands.md`) |
| PgUp / PgDn (Ctrl: all the way) | raise / lower the periscope while the key is held: the scope moves at its own rate and stops where it is when the key is let go (the data's `Rise_periscope` / `Lower_periscope`, repeat flag `R`; `Input::periscope_hold`); Ctrl+PgUp / Ctrl+PgDn: all the way without holding (`Rise_whole_periscope` / `Lower_whole_periscope`); the observation periscope at its station (`O`), else the attack periscope (`Command::Periscope`, `simulation/sensors.md` Periscopes) | yes (the original's Insert/Delete for the observation periscope: Insert is the torpedo speed here, Delete stops the periscope) |
| Delete | stop the station's periscope where it is (`Action::PeriscopeStop`; on the crew screen: to quarters) | new (the data's `Stop_periscope` and `Stop_obs_periscope` have no key in the stock, OAE or GWX command files; the original's Delete lowers the observation periscope) |
| Del / Shift+Del (navigation map open) | Del removes the selected waypoint; Shift+Del, with the plot tool in hand, clears the route (the boat's start stays) | yes (the data's help page: "Delete Object", "Delete all objects for selected tool"; no command-table entry) |
| Ctrl+click (plot tool, a waypoint selected) | inserts a waypoint after the selected one (a plain click drops the points after it; a click on the boat selects her start, which Del never removes) | yes (the help page: "Insert Waypoint") |
| Shift+PgUp / Shift+PgDn | master volume ±10 % (unmutes) | new (PgUp/PgDn raise/lower the periscope there; Shift is unbound) |
| F1 (the table's `Help`) | the data's help page in the game, over the open console, and over every front-end screen (the museum, the final page, message boxes; `ui/screens.md`, "Help page"); OpenSH's own controls list without the page or with the text HUD | yes |
| Esc | cancel the stadimeter, close the manual or the list, quit | Esc opens the options there |

**Guns** (`guns_ui.rs`, `gun_hand.rs`, `window/gun_hand.rs`; at the deck gun F10 or the
flak gun F11 station). At a gun station the player lays the gun himself: the gun shown is
in his hand (the deck gun's mount, at the flak the seat's mount). A drag of the mouse
(never inverted: left turns left, up raises) and the optic keys (the data's `To_*`
commands, as at the periscope) move where he wants it laid, scaled down by the sight's
zoom; the simulation trains and elevates the mount there at its traverse speed within its
traverse arc and elevation limits (*data*; `GunCommand::Lay`), and the view shows where
the gun points (the camera follows the gun, it does not drive it). Space fires it (the
data's `Fire_gun`, Space, repeating while held: a pull every 0.1 s, *ours*;
`GunCommand::Fire`); with the station's crew not at the gun the press is refused with the
data's line (the deck gun not crewed, 654; the flak not active, 655). While the player
lays a mount its crew neither chooses a target nor fires; leaving the station (or another
view, the map, the crew screen) gives it back to the crew. The data's `Gun_manual_mode`
(no key in any set: bind it on the remapping page) toggles between the player's hand and
the crew's: given to the crew they fire at will, and Space is then the data's
`Lock_guns_target` as before: it targets the locked contact (else the one nearest the
view bearing, else the land site within 15° of the view bearing and 20 km:
`guns_ui::pick_site`, `GunCommand::TargetSite`) and fires at will, again holds fire.
`Shift+G` man the gun / crew below, `V` next ammunition (AP, HE, AA, SS), `Tab` or the
wheel zoom; F11 again the next flak gun, `F`/`T`/`G` the main, `A01`, `A02` flak gun (the
original's defaults). Scripts: `gun <deck|flak> lay <bearing°> <elevation°> [mount]`,
`gun … free`, `gun … trigger` (`documentation/game/script.md`).

**Deck stations** (`game_hud::{on_deck, bridge_above_water, station_available,
available_station}`): the bridge (F4), binoculars (`B`), UZO (`U`), deck gun (F10) and flak
(F11, `F`/`T`/`G`) can be manned only while the bridge is above water: the boat's reference
point (the surfaced waterline, `Depths::reference_depth` of the gauge) at most the
simulation's surfaced tolerance (0.5 m, `sensors::SURFACED_MAX_DEPTH`) under the sea, the
rule that also sends the bridge watch and the gun crews below (stock VIIC: keel depth up to
about 5 m). Dived, their keys and stations-column buttons do nothing and the view stays
(observed in the original stock game, at 12 m:
`notes/observed/ui/stations.md`; the UZO and binoculars were not tried, *ours by the same
rule*). The data has no message for it (the menu strings' "submerged" refusals are for the
crew screen, burials, repairs, the radio and returning to base), so none is shown; the
program log notes it. The column's buttons for these stations are disabled while dived
(`HudModel::unavailable`, the layout's disabled look). A player on one of them when the
boat goes under is moved to the command room (*ours*: not observed; the crew leave the
bridge and the guns at the same moment, `crew` `on_dive`, and a dive order with gun crews on
deck waits for them, below). A headless `--station` the dived boat cannot man shows the
command room (the log says so). The contact dialog does not offer the guns while dived
(`spotting::GunGate`). In the simulation a dived boat's guns cannot be manned, laid or fired,
scripted orders included, and any men at the guns are gone, however she went under
(`guns::update`; they must be manned again after surfacing). The gun page (`opensh-ui` `GunPage`): the four shell pictures with
the chosen kind lit, the loading bar and the counts (ready in the clip white, the kind's
rounds aboard grey, in the page's shell-number font), the deck gun's red aim mark at 1×
(observed in the original stock game,
`notes/observed/ui/stations.md`). The officer orders "man
deck gun", "man flak", "clear deck", "fire at will" and "hold fire" do the same. Orders go
out as `Command::Guns`; the gunner answers in the log ("WO: Firing at will", strings
1054/1055 deck, 1063/1064 flak). A dive never waits for the gun crews: the chief answers
at once (log line, alarm call, dive sequence and bell with the key) and the crews go below
as she goes under.

Enter fires through the TDC (`simulation/tdc.md`, "TDC"): the fire control's tube, running
depth and speed setting go to the TDC (also whenever `Y`, Home/End or Insert change them),
then, unless the TDC is locked, the view's compass bearing as the optic bearing (in the
external view: the direction the camera looks), then the fire order. Unlocked with no
target data the torpedo runs along the view bearing; after `L` the TDC gets the
contact's data (without manual targeting) and leads the target. The HUD's `TDC:` line
shows the lock, bearing, range, AOB (S/P = starboard/port), speed, the gyro angle and run
time, with warnings beyond the gyro limit or the torpedo's range. Scripted `fire` orders go
the same way (`controls::fire_through_tdc`); only one with `bearing=` bypasses the TDC
(`Command::Fire` on that course).
