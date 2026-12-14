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

Clickable objects (`Focusable3DObj` of a `.cam`): only the bridge's UZO so far
(`opensh::bridge_pick`, `documentation/game/controls.md`): the unit loader keeps the
clickable objects of the `.cam` beside every file of the boat and its equipment
(`opensh_assets::Model::focusables`); `bridge_pick::station_of_command` maps a command to a
station (`UZO camera` → UZO), and the boxes ride with the hull's pose. A boat with a drawn
UZO but no clickable one in the data (OAE's own towers have no `.cam`; OAE's `Turm7c_3`
targets a node its file lacks) gets the UZO's own bounds (`world::uzo_bounds`, the node the
UZO eye sits on; *ours*). `tests/it/real_bridge_pick.rs` checks every boat of the three sets
at three dates. The rooms' clickable
objects (navigation and attack map, crew control, log, the cameras to the next room) are
in the same form but not picked yet; the tower's `Watch officer` objects sit on mesh-less
sockets and give no box.
