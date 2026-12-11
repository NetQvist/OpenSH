# Navigation map, sensor and radio stations

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, pages 13–15, 21, 26–27, 31, read 2026-12-11. Paraphrased, not copied. Screenshots are tiny (about 320×240 px in the PDF); their labels are mostly illegible, so screenshot descriptions are layout only. |

Room layout (p. 15): the radio room holds the radio station, the sound (hydrophone) station and
the captain's log; the navigator's station is in the command room.

## Navigation map (key F5, p. 21)
- Where the player plots the boat's course.
- The realism settings change how information is presented on the map (details not given here).
- Only station where time compression above ×32 is allowed (p. 13).
- Tools sit in the **upper right corner**, listed left to right:

| # | Tool | Function |
|---|------|----------|
| 1 | Zoom in | enlarge the map |
| 2 | Zoom out | reduce the map |
| 3 | Marks | drop markers to remember e.g. possible contact positions or important places |
| 4 | Liner | draw lines and measure the distance between two points |
| 5 | Compass | draw circles and measure ranges |
| 6 | Plot course | lay out the course as a series of waypoints |
| 7 | Delete | remove marks, lines, circles or waypoints |

- Panning: hold the left mouse button and drag to reach neighbouring areas.
- Navigator orders (search patterns, range/time reports) are in `officer-orders.md`.

### Screenshot: navigation map (p. 21)
- The chart fills almost the whole screen: sea with depth shading, coastlines (land drawn
  light), a grid of large squares each carrying a small grid label, a few named ports marked with
  dots.
- A plotted course: straight legs joining waypoints; each waypoint has a two-line text label
  (apparently a time and a further value). The boat symbol (a small arrow-like marker) sits at
  one end of the course.
- A drawn circle with crossing lines inside it (compass and liner tool output) around one area.
- A distance scale bar along the lower left edge; a compass rose at the lower right of the chart.
- A thin strip of tool icons at the very top right (not legible at this size).
- Shared HUD along the bottom (officer portraits, message log with chief-engineer style entries,
  three dials).

## Radar station (key R, p. 26)
Manual operation of the radar.

| Control | Function |
|---------|----------|
| Radar on/off | switches the radar on or off |
| Direction handler | left-click it to change the direction (the text says "listening direction", wording apparently copied from the hydrophone entry) |
| Range scale | **4,500 m** or **15,000 m** |
| Radar mode | two modes: **Continuous** and **Focus** (their difference is not explained) |
| Range | the range to the contact is read at the **lower left** of the radar display |

- Hint: radar detects both ships and aircraft, but using it betrays the boat's presence.

### Screenshot: radar station (p. 26)
- A dark instrument cabinet. Centre: a round display screen (CRT) framed in a bezel, with a small
  row of indicator lamps / buttons below it.
- Left: a panel with a small meter, a square grille and several knobs.
- Upper right: a semicircular dial with dense curved scale markings and a meter above it.
- In front, lower centre: a clock-like round gauge.
- Shared HUD along the bottom.
- Which part is the "direction handler" and where the range readout is cannot be made out.

## Hydrophone / sonar station (key H, p. 26)
Manual operation of the hydrophone.

| Control | Function |
|---------|----------|
| Direction handler | left-click it to change the listening direction |
| Hydrophone volume | volume of the received sound |
| Send ping | **only on boats with sonar**: left-click to send a ping along the current sonar direction; if it hits a target the range from the boat to the object is returned; every further ping makes the range more accurate |
| Information displayed (notepad) | used to add new contacts to the map |

### Screenshot: hydrophone station (p. 26)
- Centre: a large white circular bearing dial with a single needle from the centre (pointing to
  the top in the shot), the rim graduated all round with numbered marks, plus two short black
  index marks at the 9 and 3 o'clock positions.
- Below the dial: a large hand wheel (probably the direction handler — not stated).
- Upper right: a paper note pinned to the wall with several lines of text (the information
  notepad).
- A small round knob at the upper right of the dial housing (possibly volume — not stated).
- Shared HUD along the bottom; the message log shows radioman entries.

## Radio messages station (key M, p. 27)
Read, send and receive messages. Outgoing messages go to U-boat command (BdU, the commander of
the U-boat arm):

| Message | Precondition | Effect |
|---------|--------------|--------|
| Send contact report | – | passes exact enemy positions to BdU; may lead to air force or navy attacks on them |
| Send patrol report | – | reports torpedoes left, fuel level, boat and crew state; BdU may move the boat to a new patrol grid to suit, or order it home |
| Request orders | – | BdU may send the boat to patrol another grid |
| Request escort to base | only near a German base | an escort is sent to bring the boat into base |

(No screenshot of this station in the manual.)

## Captain's log (key K, p. 27)
- Records ships sunk, aircraft shot down and other useful information.
- Each entry carries a date, a class/type and a tonnage.

### Screenshot: captain's log (p. 27)
- A sheet of paper in a folder, with typewritten entries in blocks; four paper tabs stacked on
  its right edge labelled **First**, **Previous**, **Next**, **Last** (paging).
- First block (apparently the patrol start): date/time, a location line with longitude/latitude,
  then weather lines (clouds, precipitation, fog, wind speed in metres per second, wind
  direction) — read from a blurry image, treat as uncertain.
- Following blocks, one per event: date/time, a line like "unit destroyed" (or "aircraft
  destroyed" for the last one), "Class …", "Tonnage …".
- A round dark object (desk lamp / telephone-like) at the lower left. No HUD visible in the
  shot.

## External view (free camera, p. 27)
Listed here because it is on the same manual page; the stations panel gives it key F12 (p. 14).
- Free movement around the scene. Camera height limits: **50 m above** to **300 m below** sea
  level.
- Default controls: Left / Right cursor keys rotate left/right; Up / Down cursor keys move
  forward/back.
- Alternative control (after left-clicking in the view): Left / Right cursor keys pan
  (strafe) left/right; Up / Down move forward/back; the mouse controls the view direction.

## Mission orders
- Has its own station key (F8, p. 14); the manual gives no further description.

## Active sensors and detection
- The navigator's depth-under-keel sounding uses an active echo sounder whose pings can betray
  the boat (p. 31).
- Enemy sensors are in `enemy-threats.md`; the stealth meter in `player-interface.md`.

## Open questions / inconsistencies
- Radar "direction handler" is described with hydrophone wording ("listening direction").
- Radar Continuous vs Focus modes: no explanation of behaviour.
- Hydrophone "information displayed" notepad: how contacts are added to the map is not
  described.
- Radio station key M conflicts with the recognition manual key given as M on p. 39 (p. 17 says
  N).
