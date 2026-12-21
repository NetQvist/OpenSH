# Game: debug views of the units

Testing aids of our own, beyond the game's stock features, for watching what every unit is doing: labels
over the units in the 3D views, a unit list, and a reveal of every unit on the navigation and
attack maps. All are off by default and work only with `--debug` or `[Debug] Enabled=1` in
the settings file (`settings.md`), so normal players cannot switch them on by accident.

## The debug aids together

| Aid | Turn on | What it is for |
|-----|---------|----------------|
| Debug panel of weather and time | `--debug`, Ctrl+F9 | weather and clock (`debug-panel.md`) |
| Unit labels | Ctrl+F10 (off, compact, detailed) | every unit's state over it in the 3D views (below) |
| Unit list | Ctrl+Shift+F10 | one line per unit, nearest first (below) |
| Map reveal | Ctrl+Shift+F9 | every unit on both maps, in every mode, the career included (below) |
| Debug marker poles | Shift+F12, `--markers` | poles over torpedoes and dived boats (`controls-stations.md`) |
| Performance overlay | Ctrl+Shift+F12, `--perf-overlay` | frame cost (`performance-overlay.md`) |
| Sensor rings | a click on a ship on the navigation map | the crew's contacts' sensor ranges (`maps.md`) |
| Hot reload of the data | the game paused, or `R` in the weather panel | edited data files applied to the running game (below) |

The keys: Ctrl and Shift with F9 and F10 are bound in none of the three sets' command tables
(they bind F9, F10 and F11 without modifiers only); Ctrl+F9 alone is the weather panel's.

## What the views read

The simulation's `opensh_sim::debug_view::DebugView`, a read-only capture of `SimState`
(`DebugView::capture`): it gives no order, makes no contact and draws on no random stream.
The simulation thread captures it with each published snapshot only while one of the views is
on (`SimControl::DebugView`, a thread flag, not a simulation order), so it is never in a
save, a replay or a multiplayer stream, and nothing in the simulation reads it back. A run
with the views on is the same run as without (`debug_view/tests.rs`).

Per unit (`UnitDebug`):

- **Activity** (*ours*, a reading of the systems' own states): the player, docked, on its
  route (zig-zag), stopped or holding at the route's end, a convoy member's station,
  emergency turn, straggling, scattered or fleeing, an escort's investigating, attacking,
  searching or sweeping, an evading or shadowing AI boat and its attack, an aircraft's patrol,
  attack phase, return, landed or down, a torpedo, sinking or gone. Below 0.2 m/s a unit with
  nothing to steer for counts as stopped (*ours*).
- **Target and goal**: whom it is after and how it knows it (visual, hydrophone, sonar,
  radar, or only a last-known position), and the point it steers for; its waypoints ahead.
- **The player's boat**: what it holds of it (unaware, suspicious, aware, tracking) and by
  which sensors, its detection build-up, its alert and the alarm.
- **Damage**: hull, flooding, fires.
- **Weapons**: depth charges left and launchers reloading, guns ready, rounds left.
- **The escort's attack run**: approach, over the boat, opening, and the attacks made.
- **Convoys** (`ConvoyDebug`): members on station, zig-zag, the route ahead.

## Unit labels

Ctrl+F10 steps the labels: off, compact, detailed. Every unit within the range of the camera
(`[Debug] UnitRange`, default 20 km) gets a box above it, nearest first:

- **Compact**: the name and number, then what it does and what it holds of the player.
- **Detailed**: name, class and number; side, kind, speed, heading, depth or altitude; the
  activity, target and how it is held, the attack run; the player's detection, alert and
  alarm; damage; weapons.

Each label stands a little above the unit (its length × 0.15, at least 6 m; aircraft 6 m,
torpedoes 2 m: *ours*). A label that would cover a nearer one is moved up to four times above
it, else drawn faded (*ours*). A thin line runs from each unit to its goal (its target, else
its next waypoint). Colours: the side, warmer as the unit holds the player's boat (yellow
suspicious, orange aware, red tracking). They are not drawn while a map, the crew screen or
the hidden interface covers the 3D view.

## Unit list

Ctrl+Shift+F10: a panel in the weather panel's style at the top left (below it when both are
open), one line per unit within range, sorted by range from the player's boat (else the
camera): range, name and number, kind, speed, activity, target, what it holds of the player,
hull. As many lines as fit the window.

## Map reveal

Ctrl+Shift+F9: on the navigation and attack maps, every unit in play with its side colour,
heading and number (numbers only when zoomed in closer than 60 m per pixel), its waypoints
dashed, a line to its goal; the convoys ringed with their route ahead and their count on
station; wrecks circled. The mouse over a unit shows its sensor ranges (visual, hydrophone,
sonar, radar arcs) and the detailed label in a box beside it.

In a career, the campaign's traffic beyond the streaming radius is drawn too, as hollow
diamonds with their routes dashed, where the campaign's dead reckoning has them at the last
streaming update (`PatrolStreamer::offstage`, within 3000 km of the boat, *ours*; read again
once per streaming update). The mouse over one shows its name, category, course and speed and
its units. These groups are not in the simulation until they come within the streaming radius
(`campaign/layers.md`), so they have no state of their own.

A red banner at the top left says it is a debug view and not the crew's knowledge. The reveal
changes nothing the crew, the plots, the scores or the career know.

## Hot reload of the data

With the debug switch on (`--debug`), edited data files reach the running game without a
restart, for trying values out. Refused while a replay is recorded or played back and in
multiplayer, where the data's fingerprint must stay the recording's and the session's; the
refusal is reported when `R` asks for it.

**Watching.** While the game is paused, a worker thread walks the data roots every 2 s
(*ours*) and compares every file's size and write time with the last walk
(`opensh_vfs::Vfs::rescan`, which builds the index anew; a later `Vfs::shared` of the same
roots gets the new one). `R` in the weather panel (`debug-panel.md`) walks at once, paused
or not, and reports "no data file changed" when nothing did.

**Tables.** The changed files are grouped by table (`opensh::hot_reload::table_of`,
`opensh_sim::data::sim_table`):

| Table | Files | Applied to |
|-------|-------|------------|
| Unit classes | a unit folder's `.cfg` and `.sim` (`data/Sea`, `data/Submarine`, `data/Air`) | the class's parameters, read again as at the mission's load; every unit of the class follows |
| Damage zones | `Zones.cfg`, a unit folder's `.zon` | the class's hull record; the player's boat's compartments, outer zones, equipment items, armour rule and hull armour (the boats whose zones come from the data) |
| Sensors | a unit folder's `.sns`, the library's sensor files, `Sensors.cfg`, `Sim.cfg`, `Contacts.cfg` | the AI units' hydrophone, sonar, radar and eyes of their fit; the visual, acoustic, radar and warning constants and the escorts' constants |
| Tuning | whatever the profile reads | the simulation's tuning, read again (`opensh::session::data_tuning`) and applied when it differs, with the running game's pack-option overrides on top as at a start or load |
| Interface layouts | `data/Menu/*.ini`, `*.txt` | the menus, built again at their next opening; the HUD pages from the next mission |
| Effects | the particle and material libraries | the renderer's effect definitions, when the effects are the same list in the same order as at the start (the running game holds their ids); otherwise needs a restart |
| Anything else | models, textures, missions, campaign layers | not applied: reported as needing a restart |

**Applying.** The window takes the rescanned data from then on (later loads read the changed
files, and a save made after a reload records the new fingerprints of the data roots,
`saving.md`, so it loads on the changed data only; an edit that keeps a file's size does not
change a fingerprint). The simulation thread reads its tables again on a helper thread (it
reads no data itself, `threads.md`) into an `opensh_sim::data::DataReload`, stages it
(`opensh_sim::debug::stage`) and gives the order `DebugCommand::DataChanged` with its ticket,
which applies the tables with the next tick's orders. A ticket applies once. The order's
text holds only the ticket; as reloads are refused while a replay is recorded, no recording
holds one.

Units keep their state: positions, orders, damage, water, ammunition, contacts, the depth
charges left in their racks (a sensor fit's launchers are not taken). Not followed: a ship's
hit points and armour bar, set when she enters play (ships entering later take the new hull
record); the player's boat's sensors, which come from her own fit; the fire and keel tables
of `Zones.cfg`; the compartments' places along the hull.

**Per-unit lists.** A unit whose data-sized list would change length keeps the table as it
was, with a line naming the unit, the list and both lengths: the damage table's lists are
compared as a save loaded on changed data compares them (`opensh_sim::save::unit_list_mismatches`),
a class's torpedo tube mouths by their count; a class that becomes another kind of unit is
refused for all its units.

**Report.** Every applied change is printed to the console and written to the log
(a line per table: `hot reload:`, the table, the files, then the units it reaches by number
and name, at most eight named, *ours*), and so is every refusal and every file that needs a
restart.

## Settings and command line

`[Debug]` in the settings file (`settings.md`): `Enabled`, `UnitLabels`
(`Off`/`Compact`/`Detailed`), `UnitList`, `MapReveal` (0/1), `UnitRange` (km, 1–500,
default 20). The views start as set when the keys work.

Headless stills: `--unit-labels compact|detailed`, `--unit-list`, `--map-reveal [unit id]`
(with an id, the mouse is put on that unit for its hover box), `--unit-range-km` (`running.md`).

## Cost

While labels are shown the overlay is redrawn every frame (otherwise it is redrawn ten times
a second), and the simulation thread clones every unit's state per published snapshot; both
only while a view is on. The career's offstage traffic is read once per streaming update.
