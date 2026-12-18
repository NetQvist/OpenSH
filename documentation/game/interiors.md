# Game: interiors

## Interiors

`interior.rs`: the command room (F2, library camera 3), the radio room (F9, camera 8; in
boats whose radio room is part of the command room model, the command room's camera 8) and
the command room's free camera (Shift+F2, below) of the player's boat type (`data/Interior/<type>`: 2, 7, 9, 21 from
the class name). Both main views were compared with the original
(`notes/formats/interior.md`, "Cameras"). The boat's rooms are read and built on a
worker thread while the mission loads and uploaded behind the loading screen
(`documentation/ui/gpu-backend.md`, "Preloading the stations"); they stay loaded for the mission. A
station change asks for the room; the next frame shows it (a room not preloaded loads
then) and draws only the room (`Renderer::set_interior`, the auto-exposure compensation of the
room while indoors, restored outside). Mouse drag looks round inside the eye's limits,
the wheel zooms. Gauges (`interior::gauges`): keel depth, speed, rudder, course,
telegraphs at the answering needle, shaft rpm from the speed share, battery, water under
the keel, the local clock, tube switches lit for loaded tubes. The room sways with the
hull's roll and pitch; the night colour (red in stock) when the sun is below −6°. The
room's compartment's flooding, as the damage screen reports it, shows as water in the room
with its lamps flickering as it reaches them (`opensh_present::room_flood`, the graphics
option `FloodWater`; `rendering/interiors.md`, "Flood water"). Headless:
`--station command-room|command-free|radio-room --screenshot` renders the room
(`command-aft` is an old name of `command-free`).

Free camera (Shift+F2, the keyboard file's `Command_room_free_camera`; `Place::CommandFree`):
the library's command room free camera (camera 0, which no room places) starts on camera
4's dummy, looking along it, 0.7 m right, 0.35 m forward and turned 14° left
(`FREE_START`, fitted to the original's first frame: the periscope column at the left, the
ladder in the middle, the battery ammeters at the right; else on the conning tower's first
eye). `Interiors::fly` moves it each frame with the data's free-camera movement commands
(`KeyMap::free_move`, the same as the external free camera's; the keys give no other order
meanwhile): turning at the library's `RotationSpeed` (stock 120°/s, the mods 40°/s), flying
along the view, sideways and up at `MoveSpeed` × 15 m/s (stock 1.5 m/s, GWX 0.75 m/s;
*guess*, the unit is unknown), the fast keys by `MoveRun` / `RotationRun`. A sphere of
0.15 m stays clear of the room's triangles (`RoomCollider`, built the first time it moves;
*our choice*: the stock data has no collider for it), so it goes round the column and
through open doorways but not through walls. Mouse drag looks round without limits but
±89° up and down, the wheel and Tab zoom as at the eye points. Shift+F2 again keeps the
spot; F2 and back starts it afresh.
The radio room's and the conning tower's free cameras (the keyboard file's
`Radio_room_free_camera` / `Conning_tower_free_camera`, no key in any set: the controls page
binds them; `Place::RadioFree` / `Place::TowerFree`) fly the same way with their rooms'
library free cameras (`_Dummy_Cam_FreeRadioRoom` / `_Dummy_Cam_FreeConningTower`), starting
at the room's eye point (cameras 8 / 15), looking along it (*ours*: not observed).

Clickable objects (`Focusable3DObj` of a `.cam`, `notes/formats/cam.md`, "Rooms"): the
bridge's UZO and the rooms' objects.

The bridge (`opensh::bridge_pick`, `documentation/game/controls.md`): the unit loader keeps
the clickable objects of the `.cam` beside every file of the boat and its equipment
(`opensh_assets::Model::focusables`); `bridge_pick::station_of_command` gives a command's
station (`UZO camera` → UZO), and the boxes ride with the hull's pose. A boat with a drawn
UZO but no clickable one in the data (OAE's own towers have no `.cam`; OAE's `Turm7c_3`
targets a node its file lacks) gets the UZO's own bounds (`world::uzo_bounds`, the node the
UZO eye sits on; *ours*). `tests/it/real_bridge_pick.rs` checks every boat of the three sets
at three dates; the tower's `Watch officer` objects sit on mesh-less sockets and give no box.

The rooms (`opensh::room_pick`): `Interior::load` keeps each room's `Focusable3DObj` as a
`Clickable` (node, command, tooltip, `Param`, cameras) with the bounds of its node's
geometry, its invisible `pick_…` meshes included (read before the room drops them), or none
for a mesh-less node. `room_pick::target_of` maps the command (stock and pack spellings, `_`
and ` ` alike; a tube switch with its `Param`) to what a click does:

| Command | Target |
|---------|--------|
| `Navigation_map`, `Attack_map`, `Crew_control`, `Captain log` / `Captains_log` | the navigation map, attack map, crew screen, captain's log |
| `Obs_periscope_camera`, `Periscope_camera` | the observation / attack periscope |
| `Conning deck camera` | the bridge |
| `Interior fore camera`, `Interior radio camera` | the command room (F2), the radio room (F9) |
| `Interior aft camera`, `Conning tower camera`, `Conning tower periscope`, `Captains bed view` | the eye points 4 (the command room's aft spot), 15 (the conning tower), 16 (at its attack periscope), 24 (the captain's bunk) |
| the packs' `Navigator_view`, `Weapons_officer_view`, `Helmsman_view`, `Hydrophone_view`, `Radar_view` | the eye points 12, 13, 21, 22, 23 |
| `Maneuver officer`, `Navigation officer`, `Weapons officer`, `Radio operator`, `Sonar operator`, `Watch officer` | that officer's orders opened (chief engineer, navigator, weapons officer, radio man, sound man, watch officer), as a click on his portrait does |
| `Recognition_manual` (the type 2 conning tower's book) | the recognition manual opened (`N` toggles it) |
| `Toggle_open_close_torpedo_tube` (the close-ups' tube switches, the tube its `Param` 0 to 5; tooltip "OPEN/CLOSE TUBE") | that tube's outer door opened, or closed if ordered open (`Action::TubeDoorToggle`; a tube the boat lacks: nothing) |
| `Radar_toggle_on_off`, `Radar_toggle_sweep_focus`, `Radar_toggle_range`, `Radar_rotate_left` / `_right`, `Sonar_ping` (the radio room's switches) | the radar on or off; sweeping, or resting the beam where it points; the radar page's next range scale (the page opened if closed); the beam rested 10° (*ours*) left or right of where it rests or points; an active ping (`keymap`: commands of the key table with no key in any set) |
| any other command the key table implements (`Fire_torpedo`, `Toggle_TDC_autoupdate`, `Get_depth_under_sub_keel`, `Rise_whole_periscope`, …) | what its key does (`keymap::command_resolved`) |

The hydrophone's turning buttons (stock type 2's `Sonar_rotate_left` / `_right`, GWX's
`Sonar_rotate`) turn the sound station's dial 10° left or right (`KeyOp::Hydrophone`, *ours*);
every command of a clickable object leads somewhere (the real-data test checks all three
sets). **Dial grips** (`room_pick::dial_grips`, `Target::Hydrophone`): the room's dials with
a hydrophone command (`Rotate hydrophone`, `Sonar_rotate`, `Change_hydrophone_volume`: the
radio rooms', and type 2's command room's, which holds its sound station; stock 8 grips, OAE
and GWX 7; a dial without geometry is none; their box is the dial's subtree in the room's model,
`Dial::bounds`) are click targets at the hydrophone's eye point (camera 22) only; a left drag
on one turns the dial or sets the volume (`window::hydrophone`, `game/controls.md`). The
room's dials show the station: dial type 47 and the `Rotate hydrophone` dial the bearing
0–360°, `Sonar_rotate` −180..180°, `Change_hydrophone_volume` −1..1
(`InteriorState::by_command`, checked before the type's value). An eye point is shown as `Place::Camera(c)` of whichever room has camera
`c`, with the command room's station (the radio room's for 8, 22, 23, 24); the conning tower
is not preloaded and loads on its first visit.

Keys: every click target has a command of the key table. The stations, the recognition
manual (`N`), the firing lever (Enter), the periscope (Ctrl+PgUp/PgDn), the tube doors (`Y`
selects, `Q`/`W` open and close) have the data's keys; the eye points' commands
(`Interior_aft_camera`, `Conning_tower_camera`, `Conning_tower_periscope`,
`Captains_bed_view`, the packs' `Helmsman_view`, `Navigator_view`,
`Weapons_officer_view`, `Hydrophone_view`; `keymap::KeyOp::Camera`) and the radio room's
switches have no key in any set and are on the remapping page to bind; the packs'
`Radar_view` key is the radar page (a click on its object goes to camera 23). The officers'
objects open the orders as their HUD portraits do; no set binds a key to opening an
officer's orders (OAE's keys on the officer commands are its fitting keys, by the
profile's aliases).

Tooltips: hovering an object with a tooltip (`Tooltip`, a string id of
`Menu/<lang>_menu.txt`) shows its text in the HUD's tooltip box, the one most of the HUD's
buttons show theirs in (the strip above the officers, `Tip text` of `Group officers`, in all
three sets: `Hud::set_object_tooltip`), while no HUD button with a tooltip is hovered; the
objects with a tooltip only (the gauges: `FUEL`, `WATER LEVEL`) show it too,
without the hover cursor, and never hide an object a click works on. The bridge's UZO shows
its own ("UZO"). Where the original draws its 3D objects' tooltips is not observed (the
office's beside the cursor: `notes/observed/career/career-menus.md`); the HUD's box is
*ours*.

An object answers at the eye points its `CamerasList` names (all of them at the free
camera, which is no one's seat). The mouse picks by a ray from the room's camera (the eye's
or the free camera's, the room tilted by the hull as drawn: `Interiors::pick`) against the
answering boxes: the nearest, of boxes met within 5 cm of it the smallest (the log book on
the chart table; *ours*), never one holding the eye. An officer's socket has no mesh: his
box is a standing man's (0.4 m square round the socket, 1.8 m high; *ours*), picked only
where no object of the data is (it would hide the type 2 command room's chart tables and log
from the main eye). Hovering shows the data's highlight cursor and a click (press and
release within 4 px) acts, as on the bridge (no observation of the original's room clicks:
the bridge's behaviour).
Picking reads the camera only; a click changes the world only by its own command.
`tests/it/real_room_pick.rs`: every room of the three sets; every object with a command
leads somewhere but `NOT_DONE`'s; every tooltip has its text in the set's `en_menu.txt`
(1725 objects; stock all; the packs comment out 2153 and 2154, the chart tables' NAVIGATION
MAP and ATTACK MAP, and name 1857 and 1858, which no set's text has: no text shown); an eye
point it leads to exists in the boat's rooms; from a fixed eye the player stands at (3, 4,
8) rays through each object's centre and eight points round it pick it or an object in
front of it (189 objects; 13 wholly behind others, stock only type 2's aft hatch behind the
periscope).
