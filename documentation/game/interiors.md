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
hull's roll and pitch; the night colour (red in stock) when the sun is below −6°. Headless:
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
`Clickable` (node, command, tooltip, cameras) with the bounds of its node's geometry, its
invisible `pick_…` meshes included (read before the room drops them), or none for a
mesh-less node. `room_pick::target_of_command` maps the command (stock and pack spellings,
`_` and ` ` alike) to what a click does:

| Command | Target |
|---------|--------|
| `Navigation_map`, `Attack_map`, `Crew_control`, `Captain log` / `Captains_log` | the navigation map, attack map, crew screen, captain's log |
| `Obs_periscope_camera`, `Periscope_camera` | the observation / attack periscope |
| `Conning deck camera` | the bridge |
| `Interior fore camera`, `Interior radio camera` | the command room (F2), the radio room (F9) |
| `Interior aft camera`, `Conning tower camera`, `Conning tower periscope`, `Captains bed view` | the eye points 4 (the command room's aft spot), 15 (the conning tower), 16 (at its attack periscope), 24 (the captain's bunk) |
| the packs' `Navigator_view`, `Weapons_officer_view`, `Helmsman_view`, `Hydrophone_view`, `Radar_view` | the eye points 12, 13, 21, 22, 23 |
| `Maneuver officer`, `Navigation officer`, `Weapons officer`, `Radio operator`, `Sonar operator`, `Watch officer` | that officer's orders opened (chief engineer, navigator, weapons officer, radio man, sound man, watch officer), as a click on his portrait does |
| any other command the key table implements (`Fire_torpedo`, `Toggle_TDC_autoupdate`, `Get_depth_under_sub_keel`, `Rise_whole_periscope`, …) | what its key does (`keymap::command_resolved`) |

Not done: a tube's door switch (`Toggle_open_close_torpedo_tube` by its `Param`), the
radio room's radar and sound switches (`Radar_toggle_*`, `Sonar_ping`, `*_rotate_*`) and
the objects with no command (tooltip only). An eye point is shown as `Place::Camera(c)` of
whichever room has camera `c`, with the command room's station (the radio room's for 8,
22, 23, 24); the conning tower is not preloaded and loads on its first visit.

An object answers at the eye points its `CamerasList` names (all of them at the free
camera, which is no one's seat). The mouse picks by a ray from the room's camera (the eye's
or the free camera's, the room tilted by the hull as drawn: `Interiors::pick`) against the
answering boxes: the nearest, of boxes met within 5 cm of it the smallest (the log book on
the chart table; *ours*), never one holding the eye. An officer's socket has no mesh: his
box is a standing man's (0.4 m square round the socket, 1.8 m high; *ours*), picked only
where no object of the data is (it would hide the type 2 command room's chart tables and log
from the main eye). Hovering shows the data's highlight cursor and a click (press and
release within 4 px) acts, as on the bridge (no observation of the original's room clicks:
the bridge's behaviour; the data's tooltips, `Menu/<lang>_menu.txt`, are not shown yet).
Picking reads the camera only; a click changes the world only by its own command.
`tests/it/real_room_pick.rs`: every room of the three sets; every object with a command at a
fixed eye the player stands at (3, 4, 8) leads somewhere in stock; an eye point it leads to
exists in the boat's rooms; rays from those eyes through each object's centre and eight
points round it pick it or an object in front of it (189 objects; 13 wholly behind others,
stock only type 2's aft hatch behind the periscope).
