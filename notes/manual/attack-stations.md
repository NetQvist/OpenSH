# Attack stations: periscopes, UZO and TDC

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, pages 14–20 (stations panel p. 14, rooms p. 15, attack stations p. 16–20; cross-references to p. 39), read 2026-12-11. Paraphrased, not copied. Screenshots are tiny (about 320×240 px in the PDF); most labels in them are not legible, so screenshot descriptions below are marked where they rely on layout only. |

The attack procedure that uses these stations is in `torpedo-attacks.md`; torpedo type data
(speeds, ranges, pattern behaviour) in `torpedoes.md`; HUD elements shared by every station
(officer portraits, message log, bottom-right dials) in `player-interface.md`.

## Where the attack stations are (p. 15)
The manual's list of stations per room puts the **observation periscope** in the command room
and the **attack periscope** in the conning tower; the **UZO** is on the bridge together with
the deck gun and the flak guns. The stations panel (p. 14) offers a direct key only for the attack
periscope (F3); no separate key for the observation periscope is given anywhere in this part of
the manual (open question).

## Periscope station (key F3, p. 16–17)
Main optic for watching and attacking while submerged. Most boats have two periscopes:

| | Attack periscope | Observation periscope |
|-|------------------|-----------------------|
| Head size | small → harder for the enemy to see | large → lets more light through |
| Magnification | higher → better look at targets | lower |
| Field of view | narrower | wider → quicker to find targets |
| Upward tilt | normal | tilts further up → better for searching for aircraft |
| Room (p. 15) | conning tower | command room |

Both stations work the same way and use the same controls. Widgets:

### Periscope view
- Takes up most of the screen and shows the outside world.
- Clicking in it captures the mouse; mouse movement then turns the periscope.
- Keys: arrow keys turn; Shift + arrows turn fast; Ctrl + arrows turn slowly.

### Periscope up/down lever
- Needed when submerged to push the periscope above the surface.
- Click the upper or lower part of the lever to raise or lower.
- Keys: PgUp raises one step; PgDn lowers one step; Ctrl + PgUp / Ctrl + PgDn raise or lower
  fully.

### Papenberg depth meter
- Purpose: a raised periscope is easier to see the higher it sticks out, so it should be kept as
  low as possible; the meter (named after its inventor) helps with that.
- Centre: a moving liquid column = depth of the boat's **keel**; the value is read off the scale
  on the right side of the column.
- Left side: a pointer moving over a **submarine silhouette** = current height of the periscope
  head.
- Rule: pointer level with the top of the liquid column ⇒ the periscope head is just breaking
  the surface.
- Not present at the UZO station.

### Tubes status panel
- One indicator lamp per torpedo tube of the current boat.

| Lamp colour | Meaning |
|-------------|---------|
| Green | tube loaded, ready to fire |
| Red | tube being loaded |
| White | tube empty and no torpedo currently available to load into it |

- Click a lamp to make that tube the selected one.
- Keys: **Y** cycles the tube selection; **Q** opens the selected tube(s); **W** closes them;
  **I** opens the weapons management screen (torpedo loadout).

### Target notepad
- Shows the data gathered so far on the currently selected target. Its use is described in the
  torpedo attack chapter (`torpedo-attacks.md`).

### Recognition manuals
- Purpose: identify a ship correctly before firing; firing on friendly or neutral ships is
  frowned upon by the navy (i.e. penalised).
- There is one manual per nationality; the player should check all of them before deciding on
  an identification.
- Interaction: click a manual's **spine** to bring it up; click the **brackets** at the lower
  right corner of the cover to switch to another manual; click the **cover** to open it.
- Key: **N** shows/hides the recognition manuals. (Inconsistency: p. 39 calls the same key
  **M**, which p. 27 assigns to the radio messages station.)
- The pages give ship data including the draft (used for torpedo depth, p. 20) and the mast
  height that is entered on the notepad when a ship is identified (p. 39; see
  `torpedo-attacks.md`).

### Lock button
- Best way to collect target data for an attack is to lock the target: put the crosshair on the
  ship and click the Lock button.
- Key: **L** locks/unlocks.

### Gyro angle indicator (p. 18)
- Displays the firing solution delivered by the TDC; that solution is used for the following
  shots.

### Fire button (p. 18)
- Fires torpedoes from the selected tube(s) using the current firing solution.
- Key: **Enter**.

### Launched torpedoes status panel (p. 18)
- Every launched torpedo gets an icon in this panel; the icon stays until the torpedo hits
  something or runs out of fuel.
- Clicking a torpedo icon selects it and shows its timing on the chronometer.

### Chronometer (p. 18)
- Two displays:
  - **Main dial** with a needle: seconds elapsed in the current minute.
  - **Small inset dial** inside it: total elapsed time in minutes, scale up to **12 minutes**.
- Manual stopwatch, e.g. for timing a dive or a depth charge attack:
  1. first click starts it;
  2. second click stops it, leaving the end time readable;
  3. third click resets it to 0.
- Automatic torpedo timing: when a torpedo is selected in the launched torpedoes panel, a
  **red needle** shows the time left until impact.
- The impact time is computed from the range known from the optic at the moment of firing. A
  wrong range, or a target that changes course/speed, makes the timer wrong.

### Screenshot: periscope station (p. 16)
Layout, left to right / top to bottom (labels mostly illegible):
- Large circular periscope view on the left two thirds, with a reticle (horizontal line with
  tick marks, short vertical marks), a warship in view.
- The recognition manual is open as a wide panel across the lower part of the view: a ship
  side-silhouette on a grid, a row of data fields under it (apparently length, speed, draft,
  height-type values), a close (X) box at its top right and a column of small buttons on its
  right edge.
- Between the view and the right-hand panel: a tall vertical scale strip (the Papenberg meter).
- A stopwatch (the chronometer) hangs at the top, overlapping the upper left corner of the
  notepad.
- Right-hand panel, top to bottom: the target notepad (a paper sheet with several labelled rows
  and value columns, plus a bottom row with a tick and a cross icon); a labelled box with a
  small readout (gyro angle indicator); a labelled row of four tube lamps (bow tubes) and below
  it a labelled single lamp (stern tube) — matches a boat with four bow and one stern tube; a
  lever at the lower left of the panel (the up/down lever); two round buttons labelled LOCK and
  FIRE.
- Bottom strip (shared HUD): officer portraits bottom left, message log bottom centre with a
  small boat silhouette above it, three dials bottom right.

## UZO station (key U, p. 18–19)
- Historical note in the manual: most U-boat attacks were made surfaced at night; the aiming
  device for this (UZO, from the German for "U-boat target optic") sat on a rotating pedestal on
  the bridge.
- Two ways in: in the 3D view go to the bridge (F4) and left-click the big white binoculars
  mounted in its centre; or press **U** to jump straight to it.
- Only usable while **surfaced**, like the bridge itself.
- Functionally almost the same as the two periscope stations, but **without** the Papenberg
  depth meter and the periscope up/down lever.

### Screenshot: UZO station (p. 18)
- View framed by a double (binocular) circle; horizontal reticle line with a numbered scale near
  the top of the view and vertical lines; a warship on the horizon.
- A book standing at the far left edge (the recognition manual spine, with a label).
- Right-hand panel identical in layout to the periscope one: chronometer at the top overlapping
  the notepad (rows readable as bearing/range/angle-on-bow/speed-type labels, a bottom row with
  tick and cross), gyro angle box, four bow-tube lamps, one stern-tube lamp, LOCK and FIRE
  buttons. No Papenberg strip, no lever.
- Shared HUD along the bottom.

## Torpedo Data Computer (TDC) station (key F6, p. 19–20)
The TDC (German name given as "Vorhaltrechner") is the core of the attack system. From the data
the player supplies and the optic currently in use (periscope or UZO), it calculates the
**gyro angle**: how far the torpedo must turn after launch to get onto a collision course with
the target.

### Attack map
- The central element of the station: shows the own boat and all ships the sensors have
  detected.
- Click-and-drag pans it.
- The current firing solution is drawn as a **red line**.
- Zoom: **Tab** key or mouse wheel.

### Map tools
- Slide in from the top edge of the screen; buttons to zoom in, zoom out and to show a "map
  helper".

### Target data section
| Control | Function |
|---------|----------|
| Input switch (On/Off) | normally the TDC takes its data from one of the attack stations (optics); switching it lets the player adjust the data here |
| Bearing | displays and sets the bearing taken on the target |
| Range | displays and sets target range in **hectometres** (1 hm = 100 m) |
| Angle on bow | displays and sets the target's angle on bow |
| Speed | displays and sets target speed; an **inset dial** also shows the selected torpedo speed |

### Gyro-angle dial (p. 20)
- Output only (feedback): shows the resulting firing solution; cannot be set.

### Salvo switch (p. 20)
- Toggles between single shot (one tube) and salvo (several tubes); what is possible depends on
  the boat.

### Tube selection (p. 20)
- The lamp board at the top of the screen works essentially as at the periscope/UZO stations.
- In addition there are rotary selector knobs (described as historically accurate). Only the
  knob belonging to the current mode (single or salvo) is shown.
- Salvo tube selection **must** be made with the knob.

### Spread angle (p. 20)
- With a salvo prepared, shows and sets the fan angle (total opening) covered by the torpedoes.
  The manual gives no range or units on this page (see `torpedo-attacks.md` for spread use).

### Torpedo data panel (p. 20)
| Control | Settings / rules |
|---------|------------------|
| Pistol | **I** = impact only; **M** = magnetic plus impact |
| Depth | dial 0–25 m; choose it together with the pistol setting and the target's draft from the recognition manual; **actual minimum running depth is 3 m** (the dial goes lower than the torpedo will run) |
| Torpedo speed | steam torpedoes only: slow **30 kt**, medium **40 kt**, fast **45 kt** (another chapter gives 44 kt for fast; see `torpedoes.md`) |
| FAT/LUT settings | when a pattern-running (FAT or LUT) torpedo is loaded in a tube, a **green button** appears above that tube's status lamp; pressing it swaps the dials for **Straight Run**, **Second Gyro Angle**, **Pattern Leg** and **Pattern Angle**; pressing it again returns to the normal dials |

What the four pattern settings mean in terms of torpedo behaviour is in `torpedoes.md` (the
manual does not give their ranges on this page).

### Fire button (p. 20)
- Launches the selected tube(s) with the data as set. Key: **Enter**.

### Screenshot: TDC station (p. 19)
Layout (labels under the dials are illegible; mapping to the text is by position and count):
- Attack map fills the background: a grey chart with a fan of lines radiating from one point
  (bearing/solution lines), arcs at several radii, small unit symbols; a small text legend at
  the upper left; a scale bar at the lower left.
- Top centre: three map tool buttons — zoom in (magnifier with +), zoom out (magnifier with −)
  and **?** (the map helper).
- Top right, in a dark frame: a rotary knob followed by five tube lamps (the tube lamp board
  plus the selector knob).
- Right column of dials, top to bottom: one large dial with two small dials beside it; then two
  large dials side by side with a small round button between/above them.
- Bottom row, left to right: four round dials of the same size (consistent with Bearing, Range,
  Angle on bow, Speed), a small round button, and a framed pair of dials (consistent with the
  gyro-angle output, shown as two dials, possibly coarse and fine — not stated in the text).
- Shared HUD along the bottom.

## Open questions / inconsistencies
- Recognition manual key: N (p. 17) vs M (p. 39).
- Fast torpedo speed: 45 kt here (p. 20) vs 44 kt in the history chapter (p. 50).
- No key for the observation periscope; F3 is called "Attack Periscope" in the stations panel list
  (p. 14) but "Periscope Station" in the heading on p. 16.
- Exact meaning of "map helper" (the **?** tool) is not explained.
- The gyro-angle output appears as two dials in the screenshot; the text speaks of one dial.
