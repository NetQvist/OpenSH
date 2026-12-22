# Controls: console, gun stations and deck stations

Part of [controls.md](controls.md) (the key table, mouse and camera controls).

**Console** (`Console`, Scroll Lock in every set): the layout's `Page Console` (a text over
the top half, a one-line edit box, its backdrop) over the game; the data has the page and
the key, nothing of what the console does, so its commands are OpenSH's own: `help`,
`commands` (the key table's commands by name), `time <n>` (time compression, within the
usual limits), `clear`, or any command of the key table by its data name (`Crash_dive`,
`Set_course`, ...), done as its key does; Enter runs the line, Escape or Scroll Lock closes
the console (its lines: our string table 90829–90831). Left without a function, each with
its reason in `keymap::UNHANDLED`: `Fire_gun` (Space: with a gun in the player's
hand OpenSH's own Fire, above) and `Cam_wheel_zoom` (the wheel: OpenSH's zoom handling).

| Key | Action | Data key? |
|-----|--------|---------------|
| `` ` `` | all stop | yes |
| `1`–`5` | ahead slow, 1/3, standard, full, flank | yes |
| `6`, `7`, `8`, `9` | slow, half, full, emergency astern | yes |
| Up / Down | telegraph one step ahead / astern; in an optic: tilt the view up / down while held (as Left / Right there) | new (the data's `To_up` / `To_down` in an optic) |
| `[` / `]` / `'` | hard to port / starboard, amidships | yes |
| Left / Right (Shift) | ordered course −/+10° (1°); in the open manual: page | new |
| Arrows in an optic (Shift fast, Ctrl slow) | turn (left / right) and tilt (up / down) the periscope, UZO or binoculars while held: 0.175 rad/s of the unmagnified field, divided by the power (the picture moves alike at every power), Shift 4×, Ctrl a fifth (rates *ours*: the data has the commands, no rates; `KeyMap::optic_turn`, `View::turn_optic`); not while a map, the manual, the stadimeter or the crew screen is open | yes (the data's `To_left` / `To_right` / `To_up` / `To_down` and their `_fast` / `_slow`, repeat while held, at both periscopes) |
| `S` | surface | yes |
| `E` | blow ballast (emergency surface, the data's key help): `Command::BlowBallast`, the HP blow at once and up at about 15° until the bow breaks ("Blow ballast", text 1034) | yes |
| `P` | periscope depth (the class's `PeriscopeDepth`; 11 m if the class has none) | yes |
| `D` / Shift+`D` | dive: on down towards the class's `MaxDepth` until another order (`Action::Dive`) / 10 m shallower | `D` yes (the data's `Dive`: the boat does not stop by itself); Shift+`D` new |
| `A` | maintain current depth | yes |
| `C` | crash dive | yes |
| Enter | fire the selected tube (or the salvo) along the TDC's solution; while measuring: accept the stadimeter | yes |
| `Y` / Shift+`Y` / Ctrl+`Y` | next tube / next bow tube / next stern tube (wraps; the lamps also select by click) | yes ("cycle tubes"; the data's `Cycle_fore_torp_tube`, `Cycle_aft_torp_tube`) |
| `Q` / `W` | open / close the selected tube's door, every tube of the salvo selection (the weapons officer reports it). Only a loaded tube opens ("Tube N empty, sir!" / "Tube N loading, sir!" otherwise); a tube opened in advance fires at once, a shut one is opened by the fire key first ("Opening tube N!", the shot leaves when the door is open; every torpedo `.sim` has `auto_open`); after a shot the door shuts by itself | yes (the data's `Open_sel_torpedo_tube`, `Close_sel_torpedo_tube`) |
| `I` | weapons screen (again or Esc: close; the weapons officer's "Weapons" order opens it too) | yes (`Weapons_mng`) |
| Home / End | torpedo running depth ±1 m (1–25 m) | new |
| Insert (only where the set's file binds it to no command) | next torpedo speed setting | new |
| `L` | lock the TDC on the contact nearest the crosshair inside the optic's field (external view: the nearest contact, camera turned to it); again: unlock | yes ("lock view to target") |
| `N` | recognition manual (Left/Right page, Space identify, `N`/Esc close) | yes |
| F2 / F3 / F4 | command room (the boat's interior, camera 3) / attack periscope / bridge view (surfaced only, see "Deck stations" below) | yes |
| Shift+F2 | the command room's free camera (`Command_room_free_camera`): starts aft of the periscope column looking forward; the data's free-camera keys fly it through the room (Up/Down or numpad 8/2 forward/back along the view, Left/Right or numpad 4/6 turn, Ctrl+Left/Right or Left/Right while dragging strafe, Home/End or numpad 7/1 up/down, numpad 9/3 look up/down, Shift fast), mouse drag looks round, wheel and Tab zoom; it stays inside the room | yes |
| F9 | radio room (camera 8) | yes |
| `H` (the data's `Toggle_hydrophone_view`) | the sound station: the radio room's eye point at the hydrophone (camera 22, `Hydrophone_view`); again: back to the radio room's view (the data's `GoBack`). While there (no map, page or crew screen over it) the player listens himself (`opensh::hydrophone`, "Hydrophone station" in `game/sound.md`): Left / Right turn the dial 1° (Shift: 10°), the wheel 2° a notch (Shift+wheel: the volume; OAE's `Sonar_rotate` and `Change_hydrophone_volume` are the wheel), a drag on the dial or its hand wheel turns it (0.5° a pixel, right or up clockwise), on the volume knob sets the volume; the room's dials follow. The interior page's notepad (`Page interior`, `Bloc notes`) shows the dial's bearing (relative, three digits) and a contact type (`Next type`: Unknown, Warship, Merchant, Submarine, strings 820–823); `Accept` plots the bearing from the boat on the maps as a dashed 10 km line with the type's word (a map drawing, erasable, saved). Meanwhile the sound man's automatic contact reports pause (`EventLog::set_player_listening`; his alarms go on) and resume when the player leaves. Steps, drag rates and the plot are *ours* | yes (key, eye point, layout) |
| Mouse drag / wheel / Tab in a room | look round inside the eye point's limits (the free camera: all round) / zoom (no move) / zoom steps 1, 1.75, 3× | yes |
| F12 | free camera (below); F12 again in the free camera brings it back above the player's boat (*ours*); with the realism option "No external view" the ship camera on the boat instead (*our reading* of the option's text: only cameras tied to the boat) | yes |
| `,` in the free camera / in the ship camera | the ship camera on the boat, starting on its starboard beam, bow to the right / the ship camera on the next ship or boat the player's own sensors hold (`game/controls.md`, "The cameras' next and previous units"), again on its starboard beam (`View::ship_on`); with "No external view" `,` and `.` do nothing | yes |
| `O` / `U` / `B` | observation periscope / UZO / bridge binoculars (UZO and binoculars surfaced only) | yes |
| The stations column's buttons beside the stations | "UZO Up" the UZO view (the key `U`) and "UZO Down" back to the bridge (F4); "Lower Attack Periscope" and "Lower Obs Periscope" take the mast all the way down (the data's `lower_whole_periscope`, `lower_whole_obs_periscope`); GWX names its two periscope station buttons "AtkScope" and "NightScope": the attack and the observation periscope stations as the others' "Periscope" and "ObsScope" (`game/hud.md`) | yes (the layout's buttons; their order is the key's) |
| Mouse on the UZO in the bridge view (F4, not the binoculars) | the data's hover cursor (`Highlight` of `Menu/MouseCurs/Mouse.cfg`; the system's arrow without it; `game/controls.md`, "Mouse cursors"); a left click (press and release at most 4 px apart, *ours*; farther is a drag that looks round) switches to the UZO station as `U` does. The clickable object is the tower's own: the `Focusable3DObj` of the fitted tower's `.cam` with the command `UZO camera`, on the UZO's mesh node (`opensh::bridge_pick`; a tower without one in the data: the UZO's own bounds, *ours*, `documentation/game/interiors.md`), picked by a ray from the eye through the mouse against the node's bounds on the hull's current pose | yes (the data's clickable object) |
| Mouse on a room's clickable object (F2, F9, Shift+F2 and the eye points they lead to) | the data's hover cursor as on the bridge, and the object's tooltip text in the HUD's tooltip strip above the officers (also over the gauges, which have a tooltip only; its position is *ours*); a left click does what the object's command leads to: a station (the maps, crew screen, captain's log, periscopes, bridge, the other room), another eye point of the rooms (the command room's aft spot, the conning tower and its periscope, the captain's bunk; the packs' station views), the officer's orders, the recognition manual, a tube's door open / closed (the close-ups' tube switches), the radio room's radar switches (on/off, sweep/focus, range, turn the beam 10° left / right, *ours*) and ping, or the command's key (the firing lever, the TDC's auto update, the echo sounder, the periscope up / down). The hydrophone's turning buttons (type 2's `Sonar_rotate_left` / `_right`, GWX's `Sonar_rotate`) turn the sound station's dial 10° (*ours*); at the hydrophone's eye point its dial, hand wheel and volume knob turn by a drag (below). Only the objects the eye point's camera lists; at the free camera all. The eye points' commands (`Interior_aft_camera`, `Conning_tower_camera`, …) and the radio room's switches have no key in any set: bind them on the remapping page. Picked by a ray from the room's camera (`opensh::room_pick`, `documentation/game/interiors.md`, "Clickable objects") | yes (the data's clickable objects; their behaviour is the bridge's) |
| Mouse on the TDC panel | notepad, stadimeter, clock, send, reset, TDC dials, tubes, LOCK, FIRE (Shift: coarse steps) | the stock station panels are mouse-driven |
| F5 / F6 | navigation map / attack map (again: close); map keys and Ctrl+key tools in "Maps" | yes (F6 is the TDC station there, whose chart is the attack map) |
| Tab, wheel | zoom: the camera's next level (Tab, wrapping) / one level in or out (wheel; OAE also Ctrl+= / Ctrl+-), see "Camera zoom" above | yes (the data's `Cam_zoom_cycle`, `Cam_wheel_zoom`, `Cam_zoom_in`, `Cam_zoom_out`) |
| `=` / `-` (main block) | course to the view's bearing / the view along the boat's heading | yes (the data's `Heading_to_view`, `View_to_heading`) |
| `;` | snorkel depth (snorkel up) | yes (the data's `Snorkel_depth`) |
| `,` / `.` | previous / next unit (external camera: the boat and the units the player's own sensors hold, `game/controls.md`); in the remote camera the previous / next weapon in flight | yes (the remote camera's: *ours*) |
| `V` | the event camera's picture over the whole screen and back (at the guns: next ammunition) | yes (the data's `Focus_on_event_cam`) |
| Numpad 0 (packs) | back to the station shown before | yes (the packs' `Go_back_to_prev_cam`) |
| OAE Shift+`E` / Ctrl+`E` | recharge / standard propulsion | yes (the pack's `Propulsion_recharge` / `_standard`) |
| OAE Ctrl+`W` / Ctrl+`Q` | the weather report / the nearest visual contact | yes (the pack's `Report_weather`, `Report_nearest_visual_contact`) |
| GWX Shift+`L` | the weapons officer identifies the target | yes (the pack's `WP_Identify_target`) |
| `Z` | silent running on / off | yes |
| Shift+`H` | active sonar ping along the view bearing; a boat without an active sonar (`PlayerView::sonar_fitted`) sends nothing and the sound man answers "sonar off" (the data's line and voice, as his menu's sonar orders) | new |
| `R` | the radar page: a heading-up scope over the 3D view (the data's `Radar_view`; the data has no layout for it, only the radio room's view; `opensh_hud::radar_page`): rings at quarters of the range labelled in hectometres, the beam, the ten nearest echoes (`RadarView::scope_echoes`; `simulation/sensors-radar.md`, Scope), the range label lower left (the nearest echo under the beam at that moment: the beam is the arc from where the sweep stood one frame before (`RadarView::previous_beam`) to where it stands now, widened ahead (clockwise) by the set's `SweepArc` (`beam_width`): always one-sided, a resting beam covers `SweepArc` clockwise from where it rests and there is no centred window; arcs of successive frames join without gaps, so per-tick arcs cover the same bearings; in metres on four drums with the thousands drum stopping at 9, `0000` the moment no echo is under the beam or it lies outside the scale, no resting value:); `Esc` closes | new |
| Ctrl+`R` | on the radar page, the next range scale (the data's `Radar_toggle_range`, no key in any set; short 4.5 km and long 15 km:, no data key holds them) | new |
| Shift+`R` | no built-in binding (radar on / off has no key:; the radio room's switch and a pack's own key binding remain); the HUD line shows the set, its contacts, the warning receiver's state (no bearing) and the decoys left | new |
| Ctrl+`J` | deploy a sonar decoy (the data's `Deploy_decoys`); "Deploying decoys!" (chief, voice), "Decoys not available!" when none is fitted or left | yes (`Commands_en.cfg`) |
| F7 | crew and damage screen (below; again or Esc: close) | yes (crew management) |
| Shift+F12 | debug marker poles on / off | new |
| Scroll Lock | the console (above) | yes (the data's `Console`; the console's commands are ours) |
| Ctrl+F9 | with `--debug`: the debug panel of weather and time on / off; its keys: `debug-panel.md` | new (F9 and Shift+F9 are bound or ours; Ctrl+F9 is unbound in the command tables of all three sets) |
| Ctrl+F10 | with `--debug` or `[Debug] Enabled`: the units' debug labels off, compact, detailed (`debug.md`) | new (F10 is bound without modifiers only in the command tables of all three sets) |
| Ctrl+Shift+F10 | with `--debug` or `[Debug] Enabled`: the unit list on / off (`debug.md`) | new (as Ctrl+F10) |
| Ctrl+Shift+F9 | with `--debug` or `[Debug] Enabled`: the map reveal on / off (`debug.md`) | new (F9 is bound without modifiers only in the command tables of all three sets) |
| Ctrl+Shift+F12 | performance overlay on / off (also in the menus) | new (F12, Ctrl+F12 and Shift+F12 are bound in the command tables of all three sets, Ctrl+Shift+F12 in none) |
| Numpad `+`/`−` | time compression up / down (above ×32 only on the navigation map) | yes |
| Shift+`N` | OAE and GWX: the time-compression minimum (×128) on / off: contacts and the contact dialog no longer drop compression below it on the navigation map (`simulation/attention.md`); not in the data's command file (fixed key) | the packs' patch key |
| Backspace or Pause | pause | yes (Backspace) |
| `\` or Numpad `*` | sound off / on (message in the log) | new (both keys are unbound in the stock command table) |
| PgUp / PgDn (Ctrl: all the way) | raise / lower the periscope while the key is held: the scope moves at its own rate and stops where it is when the key is let go (the data's `Rise_periscope` / `Lower_periscope`, repeat flag `R`; `Input::periscope_hold`); Ctrl+PgUp / Ctrl+PgDn: all the way without holding (`Rise_whole_periscope` / `Lower_whole_periscope`); the observation periscope at its station (`O`), else the attack periscope (`Command::Periscope`, `simulation/sensors-periscopes-acoustic.md` Periscopes) | yes (Insert / Delete: the observation periscope up / down while held, from any station, the data's `Rise_obs_periscope` / `Lower_obs_periscope`, flag `R`) |
| Delete (only where the set's file binds it to no command) | stop the station's periscope where it is (`Action::PeriscopeStop`; on the crew screen: to quarters) | new (the data's `Stop_periscope` and `Stop_obs_periscope` have no key in any set; Delete lowers the observation periscope wherever the file says so) |
| Right mouse button | return to the previous view: the view shown goes to the view its command's `GoBack=` line names (each set's file; the packs differ from stock); a view with no such line goes back to the station shown before (`window/go_back.rs`) | yes (the help page: "Return to Previous View") |
| NumPad Del | hide / show the interface | yes (the help page) |
| Ctrl+NumPad Del | the mark on the sea over the own dived boat off / on (`rendering/effects/surface-mark.md`); in no command file and on no help page | yes (*reference*) |
| Ctrl+F11 / Ctrl+F8 | take a screenshot / show the frame rate (the performance overlay, also Ctrl+Shift+F12); Print Screen takes a screenshot as well | yes (the help page) |
| Escape | the options menu (closes an open page first) | yes (the help page) |
| Del / Shift+Del (navigation map open) | Del removes the selected waypoint; Shift+Del, with the plot tool in hand, clears the route (the boat's start stays) | yes (the data's help page: "Delete Object", "Delete all objects for selected tool"; no command-table entry) |
| Ctrl+click (plot tool, a waypoint selected) | inserts a waypoint after the selected one (a plain click drops the points after it; a click on the boat selects her start, which Del never removes) | yes (the help page: "Insert Waypoint") |
| Shift+PgUp / Shift+PgDn | master volume ±10 % (unmutes) | new (PgUp/PgDn raise/lower the periscope there; Shift is unbound) |
| F1 (the table's `Help`) | the data's help page in the game, over the open console, and over every front-end screen (the museum, the final page, message boxes; `ui/screens/help-credits.md`, "Help page"); OpenSH's own controls list without the page or with the text HUD | yes |
| Esc | cancel the stadimeter, close the manual or the list, quit | Esc opens the options there |

**Guns** (`opensh-hud/src/guns_ui.rs`, `gun_hand.rs`, `window/gun_hand.rs`; at the deck gun F10 or the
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
default keys). Scripts: `gun <deck|flak> lay <bearing°> <elevation°> [mount]`,
`gun … free`, `gun … trigger` (`documentation/game/script.md`).

**Deck stations** (`game_hud::{on_deck, bridge_above_water, station_available,
available_station}`): the bridge (F4), binoculars (`B`), UZO (`U`), deck gun (F10) and flak
(F11, `F`/`T`/`G`) can be manned only while the bridge is above water: the boat's reference
point (the surfaced waterline, `Depths::reference_depth` of the gauge) at most the
simulation's surfaced tolerance (0.5 m, `sensors::SURFACED_MAX_DEPTH`) under the sea, the
rule that also sends the bridge watch and the gun crews below (stock VIIC: keel depth up to
about 5 m). Dived, their keys and stations-column buttons do nothing and the view stays
(the UZO and binoculars follow *ours, by the same
rule*). The data has no message for it (the menu strings' "submerged" refusals are for the
crew screen, burials, repairs, the radio and returning to base), so none is shown; the
program log notes it. The column's buttons for these stations are disabled while dived
(`HudModel::unavailable`, the layout's disabled look). A player on one of them when the
boat goes under is moved to the command room (*ours*; the crew leave the
bridge and the guns at the same moment, `crew` `on_dive`, and a dive order with gun crews on
deck waits for them, below). A headless `--station` the dived boat cannot man shows the
command room (the log says so). The contact dialog does not offer the guns while dived
(`spotting::GunGate`). In the simulation a dived boat's guns cannot be manned, laid or fired,
scripted orders included, and any men at the guns are gone, however she went under
(`guns::update`; they must be manned again after surfacing). The gun page (`opensh-ui` `GunPage`): the four shell pictures with
the chosen kind lit, the loading bar and the counts (ready in the clip white, the kind's
rounds aboard grey, in the page's shell-number font), the deck gun's red aim mark at 1×.
The officer orders "man
deck gun", "man flak", "clear deck", "fire at will" and "hold fire" do the same. Orders go
out as `Command::Guns`; the gunner answers in the log ("WO: Firing at will", strings
1054/1055 deck, 1063/1064 flak). A dive never waits for the gun crews: the chief answers
at once (log line, alarm call, dive sequence and bell with the key) and the crews go below
as she goes under.

Enter fires through the TDC (`simulation/tdc.md`, "TDC"): the fire control's tube, running
depth and speed setting go to the TDC (also whenever `Y`, Home/End or Insert change them),
then, unless the TDC is locked or its optic input is off (the input switch on manual: the
bearing set by hand stands), the view's compass bearing as the optic bearing (in the
external view: the direction the camera looks), then the fire order. The tube, depth and
speed setting start as the TDC stands, in a new game and a loaded one
(`FireControl::of_player`). Unlocked with no
target data the torpedo runs along the view bearing; after `L` the TDC gets the
contact's data (without manual targeting) and leads the target. The HUD's `TDC:` line
shows the lock, bearing, range, AOB (S/P = starboard/port), speed, the gyro angle and run
time, with warnings beyond the gyro limit or the torpedo's range. Scripted `fire` orders go
the same way (`controls::fire_through_tdc`); only one with `bearing=` bypasses the TDC
(`Command::Fire` on that course).
