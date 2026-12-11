# Mission editor: units, groups, waypoints and ordnance

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed. The manual is thin here: no property dialog is pictured or tabulated, so many fields are unknown (see Open questions). |
| **Provenance** | Stock English mission-editor manual, pages 4, 5, 7, 11, 12, 14, 15 and 16, read 2026-12-11; second pass with every page image viewed (pages 14–16 are text only; the only screenshot in the whole manual is the main window on page 4, whose explorer tree is too small to read beyond its top-level names). Paraphrased, not copied. |

Scope: what the manual says about units, groups, random groups, land units, waypoints, unit
properties and ordnance. Interface, menus, time filter and simulation are in
`mission-editor-interface.md`; file/layer saving in `mission-editor-overview.md`; mission
parameters in `mission-editor-mission-parameters.md`; triggers, events and map zones as used by
triggers in `mission-editor-triggers-events.md`.

## What the manual does and does not give

- Pictured: no unit properties dialog, no group dialog, no random-group dialog, no waypoint
  dialog, no ordnance dialog. Every property listed below comes from running text only.
- Not stated anywhere: field types, units, ranges, defaults, drop-down options, or the full list
  of properties. Only the properties named in this note are known to exist.
- Reading rule used here: a property is listed only if the manual names it; anything else is
  marked "(our note)".

## Object kinds

Kinds of editable object, from the page 4 overview, the explorer tree and the working-mode list:

| Kind | Where it lives | Source |
|------|----------------|--------|
| Single unit | Mission or scripted layer (a unit is added individually, optionally grouped) | p. 15 |
| Group | Explorer node "Groups"; units combined after being added one by one | p. 15 |
| Random group | Explorer node "Random Groups" (random data layer); spawns transient instances | pp. 4, 5, 14 |
| Land unit | Land units layer: naval bases, air bases, coastal defences | pp. 4, 5 |
| Ordnance | Static unmanned defences: minefields and anti-submarine nets | p. 16 |
| Map note | Editing aid only, own save layer; "not currently used in the game" | pp. 5, 7 |
| Map zone | Explorer node "Map Zones"; referenced by the Reach Zone trigger | explorer tree; see triggers note |

Layer membership of naval traffic and warships (from p. 4):

| Layer | Content |
|-------|---------|
| Random layer | All naval traffic, from convoys to local fishing boats |
| Scripted layer | Warship patrols, hunter-killer groups, military task forces and the minefields |
| Land unit layer | Naval bases, air bases, coastal defences |

Note the placement of minefields: the manual files them under the scripted layer, while the
roster tab for them is called Ordnance. Whether anti-submarine nets also belong to the scripted
layer is not stated (our note: probably, being the same kind of object as minefields).

## Roster (tabs) and placement workflow

1. The roster is the right-hand panel. Tabs: Sea, Sub, Air, Land, Ordnance, Explorer (see
   `mission-editor-interface.md`).
2. Pick an entity in the roster and drag it onto the map. Units are added one at a time and can
   then be put into groups.
3. If the dropped unit does not appear, check the time filter: it may not be available in the
   displayed period.
4. Left-click the unit to select it. Then:
   - right-click the unit: opens its properties;
   - right-click empty map: adds a waypoint (for the selected unit or group).
5. Edit > Copy / Paste works on a selected unit; the pasted copy appears at the mouse cursor.
   Whether groups, waypoints or ordnance can be copied is not stated.
6. Only entities currently loaded are shown. Every single mission is merged with the campaign
   data by the game, so check the campaign data as well (Merge it, ideally as not savable;
   see the overview note) to avoid collisions or missing traffic.
7. Helpers while placing: terrain height under the cursor (key H) shows how much water there is
   for submarines to dive in; Radius Ruler (R) measures distances; Render Accurate shore line
   (O) gives more precise coasts for placement at high zoom; the status bar shows cursor
   latitude and longitude (metres and degrees).
8. Mouse mode: left button toggles between Pan and Select with Space; Radius Ruler overrides Pan.

## Unit properties named by the manual

| Property | Type / unit / range / default | What the manual says |
|----------|-------------------------------|----------------------|
| Heading | not given | Initial heading. Called of obvious importance. |
| Speed | not given | Set on the unit and also per waypoint; the waypoint value changes behaviour from that waypoint onwards. |
| Unit version | not given (drop-down presumed, our note) | Determines the unit's sensors and its fixed-weapon loadout. |
| Game entry date | date; not given further | The unit exists in the game only from this date. |
| Game exit date | date; not given further | The unit is removed after this date. |

Behaviour notes:

- If a unit is not met in the game when it should be, check the entry and exit dates first: it
  may simply not be supposed to be present at that time.
- Version is not deterministic: wartime supply cannot be counted on, so a unit due a certain
  loadout may sometimes get an older one. (Our note: the engine must roll or fall back to an
  earlier version at spawn time; the chance is not given.)
- The mission start date (mission parameters) also limits which units can take part, by
  historical availability.
- Entry/exit dates also drive the time filter and simulation: only entities active within the
  filtered period are shown and simulated; colour shows allegiance at the filter's start (blue
  Axis, green neutral, red Allies).
- Random-group instances produced during simulation have no properties and cannot be selected
  (green circles). Their parent line, name and path can be toggled (Performance > Simulation).

## Waypoints

| Aspect | Behaviour |
|--------|-----------|
| Creation | Select the unit or group, right-click the map. |
| Per-waypoint speed | Set at the waypoint; applies from there onwards. |
| Random placement radius | Each waypoint has a radius inside which its position is randomised; shown with Performance > Editing > Show WP radius (grey circles in the screenshot are presumably these, our note). |
| Display | Performance > Editing > Show WP icons for all units (selected unit/group always shown); a separate pair of toggles applies during simulation. |
| ETA | Tools > Show Estimated Time of Arrival labels the waypoints of scripted units, computed from speed, departure time and distance; used to synchronise arrivals of several units at one place. |
| Ordnance | Waypoints carry the geometry of minefields and nets (below). |

Not given: waypoint properties other than speed and radius (for example wait time, formation,
depth, altitude, orders), how waypoints are reordered, moved or deleted, and the default radius.
Minefield radii use a minimum rule (below); no minimum is given for ordinary waypoints.

## Ordnance (static, unmanned defences)

### Minefields

| Item | Rule |
|------|------|
| Composition | One minefield entity plus waypoints. |
| Entity position | Anywhere on the map; it does not define where the field lies. |
| Field location | Defined entirely by the waypoints. |
| Waypoint radius | The width (extent) of the field at that point. |
| Between waypoints | Linear-style interpolation between the radii of two adjacent waypoints (manual says only "interpolation"). |
| Radius 0 | Not usable; treated as **15 m**. |
| Editor display | View > Show minefield distribution (M) draws individual mines; illustrative of density and spread only, not the real in-game mine positions. |
| Layer | Scripted layer (p. 4). |

### Anti-submarine nets

| Item | Rule |
|------|------|
| Piece length | Exactly **86.3 m**; nets exist only as chains of whole pieces. |
| Start point | The net entity itself (unlike minefields, where the entity is irrelevant to location). |
| Course | A succession of waypoints connected to the entity. |
| Snapping | When waypoints are added, the editor snaps the line to a multiple of 86.3 m. The editor also handles this when the entity is created or modified. |
| End waypoints | Moving a waypoint at the end of a segment does not always remove a segment. |
| Red helper line | Usually shows the portion of net that will appear in game to complete a final 86.3 m piece (so partial segments round up to a whole piece). |

Minimum number of waypoints, maximum net length, depth or height of nets, whether mines or nets
have per-field properties (density, depth, side), and any dates for ordnance are not stated.

## Differences between the object kinds in editing (summary)

| | Minefield | Anti-sub net | Ordinary unit / group |
|-|-----------|--------------|-----------------------|
| Entity position meaning | None (anywhere) | Start of the net | The unit's start position |
| Waypoint radius meaning | Field width at that point | Not stated | Random placement radius (our note: same mechanism) |
| Length quantisation | None (interpolated) | 86.3 m pieces | None |

## Open questions

1. Full property lists for a unit, group, random group, land unit, ordnance entity and waypoint
   (types, units, ranges, defaults). Not pictured or tabulated.
2. How a group is formed in the editor (drag onto another unit? a menu?), whether groups nest,
   and which group-level properties exist (formation, leader, side, nationality).
3. Random-group parameters: how many instances, spawn region or rule, frequency, lifetime, how
   the parent's waypoints shape the instance paths.
4. Unit version: the options, the probability of receiving an older loadout, how it interacts
   with entry/exit dates.
5. Whether entry and exit dates are required, their format and defaults, and whether the exit
   removes a unit mid-mission.
6. Meaning of heading units and the speed unit (knots is likely; not stated).
7. Waypoint radius default and range for non-ordnance waypoints; any other waypoint fields.
8. Interpolation type for minefield width; mine density and mine type settings.
9. Net height or depth and whether partial pieces are really rounded up in game.
10. Map notes and map zones: how they are created, their properties and shapes (a zone is
    only seen as a Reach Zone trigger target elsewhere in the manual).
11. Whether copy and paste work for groups and ordnance, and whether undo or delete exist
    (none are documented).
12. Roster contents (the Sea, Sub, Air, Land and Ordnance tabs are not shown open anywhere).
