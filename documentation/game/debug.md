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
