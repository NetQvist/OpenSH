# Station screens (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/<folder>/` (local only, not in git). |

Source: `sub-screens/` (timestamps 19:24:53 to 19:25:34) plus the command-room order pop-ups from
`submarine-interior/`. The always-present HUD is in `hud.md`; the 3D rooms in `../presentation/interior.md`.
Fractions are of 1920×1440. Compared with `notes/manual/attack-stations.md`,
`notes/manual/sensors-and-radio.md`, `notes/manual/crew-and-damage.md`, `notes/manual/controls.md`.

Screens shown, in order: navigation map (19:24:53), keyboard help overlay (19:24:56), attack
periscope (19:25:00, 05, 10, 13, 15), torpedo computer titled "ATTACK MAP" (19:25:21, 24), crew
and damage management (19:25:26), mission orders (19:25:28), radio room (3D, 19:25:29, 30, 32)
and command room (3D, 19:25:34).

## Start of a mission (the observer, 2026-12-13)
The original stock game starts a mission in the command room view (F2), not an outside
camera.

## Clicking the UZO on the bridge (the observer, 2026-12-13)
"On the bridge you should be able to click the 3d modelled UZO to go into that station."
The bridge view (F4) of the original lets the player click the UZO model on the tower to
switch to the UZO station. The data agrees: every stock tower's `.cam` has a clickable object
with the command `UZO camera` on the UZO's node (`../../formats/cam.md`, "Towers").
How the pointer looks over it was not observed.

## Navigation map (19:24:53)
The full observation of the map (zooms, grid, tools, course plotting) is
`navigation-map.md`.
- Title label NAVIGATION MAP. The chart fills x 0.01–0.99, y 0.04–0.82, inside a thin black frame with a
  paper-like crumpled border; a faint paper stamp/number line at the top.
- Chart style: pale cream land, pale blue sea, **pixelated (blocky) coastlines** (the land/sea
  mask is visibly low resolution, cells about 6–8 px on screen), no depth shading visible here.
- A thin green **grid** of large squares with labels in grey at the square corners: AN93, AN94,
  AN95, AN96, AN97, AN98 (two columns × three rows visible; squares about 675×405 px on screen).
  Re-measured 2026-12-12: the labels sit at the centres of the cells, not the corners: AN93 | AN94 in
  the top row, AN95 | AN96 below, AN97 | AN98 at the bottom (Wilhelmshaven in AN98). The column
  right of them (Kiel) has no label. Lines at x 78, 753, 1428 and y 282, 687, 1092; the use of
  these lines is in `notes/content/world/naval-grid.md`.
- Named places as dot plus blue text: Flensburg, Kiel, Hamburg, Wilhelmshaven. The own boat symbol (a small
  arrow in a ringed dot) sits at Wilhelmshaven, with a short line.
- **Scale bar** lower left: 0–25–50–75–100–125 KM (about 470 px for 125 km, so roughly 3.8 px/km).
- **Compass rose** lower right (faint, with N).
- **Tool strip:** only the bottom edge of a strip with about 9 tools is visible along the top right
  (y 0–15, x 0.59–1.0) with a handle tab (x 0.59–0.63) with a down arrow: the tools are **slid
  off the top edge** and appear only on hover (our note). Matches the manual's tools in the upper right
  corner and "slide in from the top" wording for map tools.
- State: boat in port, speed readout 8 Kts moving (HUD), no waypoints, marks or lines drawn.
- Cursor: a paper-plane-like arrow.
- Officer row: portrait 3 selected (gold frame); category icons above: four (chart/plot, crosshair
  circle, pencil/ruler, device icon). (our note: orders of the selected officer)

## Navigation map at a career start (2026-12-12)
Observed by an agent playing the original stock game (2026-12-12): stock data, 1024 × 768,
the first patrol of a 1939 career (1st Flotilla, Type IIA; orders: patrol grid AN16, as the screenshot shows, see `../career/career.md`), F5
right after loading in harbour (screenshot `career/c25_navmap`, local only).
- The boat (ringed dot with a short line) at Wilhelmshaven near the screen centre
  (x 511, y 328); Hamburg (blue name with a dot) to the east, Kiel's dot cut at the right
  edge. No contacts, waypoints or patrol-area marking in view (the patrol grid is off screen).
- Scale bar: from x 27 to 277 at y 605, labels `0 25 50 75 100 125 KM` below it: 125 km
  over 250 px, so 500 m per layout pixel (the `Maps.cfg` `InitialZoom`).
- Grid lines: verticals at x 127, 487, 847 (360 px = 1.5°), horizontals at y 281, 497
  (216 px = 0.9°): the two-digit cells. Wilhelmshaven lies 24 px east of the middle
  vertical and 47 px below the upper horizontal.
- Cell labels at the cells' centres: `AN95 | AN96` above Wilhelmshaven's row,
  `AN97 | AN98` in it (Wilhelmshaven in the right one), `AN99 | AN09` below. With the
  19:24:53 shot (`AN93 | AN94`, `AN95 | AN96`, `AN97 | AN98`) the labels count up by one
  per cell in two columns, not in the 3 × 3 reading order. Settled by the fuller views of
  `navigation-map.md`: AN is an irregular square (`notes/content/world/naval-grid.md`).
- Colours (both shots, sampled on the 1920 × 1440 one): sea about 140/186/196, land about
  228/231/206, grid lines about 23 % of a dark green, labels grey; the paper texture's
  stains, header line and compass rose (lower right) show through: the chart is the
  `Gui/StrTactMap.tga` sheet tinted blue for sea and lighter cream for land (our reading).

## Keyboard help overlay (19:24:56)
A full-screen translucent dark overlay over the navigation map (visible map behind it), with a
left menu in a typewriter-style display font: NAVIGATION, STATIONS, ATTACK ORDERS, OTHER CONTROLS,
and CLOSE at the bottom left. The right side lists the NAVIGATION page, grouped as SPEED CONTROLS,
DIRECTION CONTROLS, DEPTH CONTROLS, with key on the left of each line:

| Key | Command | Key | Command |
|-----|---------|-----|---------|
| ~ | All Stop | [ | Hard to Port (left) |
| 1 | Ahead Slow | ] | Hard to Starboard (right) |
| 2 | Ahead 1/3 | ' | Rudder Amidships |
| 3 | Ahead Standard | S | Surface |
| 4 | Ahead Full | D | Dive |
| 5 | Ahead Flank | A | Maintain Depth |
| 6 | Back Slow | P | Periscope Depth |
| 7 | Back Standard | ; | Snorkel Depth |
| 8 | Back Full | C | Crash Dive |
| 9 | Back Emergency | E | Emergency Surface |
| | | Z | Toggle Silent Running |

- **Differs from `notes/manual/controls.md`:** the astern keys are Back Slow, **Back Standard, Back Full, Back
  Emergency** for 6, 7, 8, 9 (notes/manual/controls.md lists 6–9 as slow, 1/3, standard, emergency), and the
  list has no "Raise/lower snorkel" (X) entry on this page. Everything else (letters, `[`, `]`,
  `'`, `;`, Z) **confirms**.
- The other three pages (STATIONS, ATTACK ORDERS, OTHER CONTROLS) were not shown.
- The HUD bottom strip stays visible under the overlay (dimmed).
- A stray text fragment (a number like "15522") at the top left of the map frame is part of the
  paper border art (our note).

## Attack periscope (19:25:00 to 19:25:15)
Title label ATTACK PERISCOPE. Layout (fractions):

| Widget | Region | Detail |
|--------|--------|--------|
| Optic view | circle centred x 0.355, y 0.445, radius about 0.28 of the width (about 540 px) | thick dark rubber/steel ring, black outside the circle; lens vignette |
| Chronometer | x 0.58–0.73, y 0.01–0.27 | pocket-watch style: a ring on top, cream face, seconds 0–60 in fives, small inset dial with 9 and 3 marks, a watchmaker's brand name on the dial, black hands with a red tip |
| Depth/height scale | x 0.665–0.725, y 0.32–0.83 | tall vertical scale on a metal pole: numbers **20 at the top to 6 at the bottom**, a yellow liquid column rising from the bottom, a red triangular marker at the left edge (y 0.62), a faint submarine silhouette behind the scale |
| Target notepad | x 0.73–0.99, y 0.00–0.41 | paper sheet with a black clip at the top; rows **SHIP:**, **RANGE:**, **ANGLE ON BOW:**, **SPEED:** each with a dash value; a grey tick and an orange X at the bottom right |
| Gyro angle | x 0.73–0.98, y 0.42–0.47 | label GYROANGLE and a **three-digit mechanical counter** (`359`, then `000`) |
| Tube lamps | x 0.73–0.96, y 0.50–0.56 | label FORE TUBES and **three** round lamps, numerals I, II, III |
| Lever | x 0.73–0.80, y 0.67–0.78 | brass up/down lever on a curved bracket |
| LOCK / FIRE | x 0.82–0.98, y 0.67–0.80 | black ring knob labelled LOCK; red round button labelled FIRE |
| Recognition book | x 0.00–0.055, y 0.53–0.82 | a leather-bound book spine at the left edge with the letters ESB (our note: a nationality tag) |
| Cursor tooltip | x 0.74–0.86, y 0.585–0.61 | "Torpedo fire control" when hovering the panel (19:25:05) |

- Reticle inside the view: a bearing scale at the top ("30 340 350 0 10 20 30", very faint
  grey), a vertical centre line, a horizontal ruler with tick marks at y 0.16 (labels "10" at both
  ends), a left vertical ruler with "10" labels, and a small magnification marker near the lower
  left of the circle ("X1.5", faint).
- 19:25:00: view completely **black** (periscope not raised yet, all depth 5 m); readouts 8 Kts,
  40 Port, 5 m; gyro `359`; lamp I has a yellow ring (selected) and all three are green.
- 19:25:05: view shows a harbour scene (yellow cranes, brick buildings, water with spray
  texture in front) after the periscope rose; the scale's yellow column reaches about the 6 mark.
- 19:25:10: after "Firing tube 3": **lamp III red/orange** (reloading), lamps I and II green;
  gyro `000`; the event-camera inset appears at lower left showing the boat from outside; the
  yellow column is higher (7 m rising).
- 19:25:13 and 15: the **recognition manual** is open (see below); the chronometer second hand has moved.
  19:25:15: a **small torpedo icon** at the very top left (x 0.06–0.17, y 0.01–0.025) = launched
  torpedoes panel (manual p. 18), in a dark empty strip.
- Differences from the manual's description: here there are **three** fore tubes and no stern
  lamp (the boat shown is a small type, see crew screen); the Papenberg-like depth meter is a
  separate pole scale rather than the silhouette-and-pointer described: the **pointer is the red
  triangle** and the **liquid column is the yellow bar** (our note). The notepad rows are bearing-free:
  SHIP / RANGE / ANGLE ON BOW / SPEED (the manual lists the notepad generally).
- The periscope view is circular inside a **rectangular full-screen layout**; no letterbox.

### Recognition manual panel (19:25:13, 19:25:15)
- Panel x 0.00–0.56, y 0.54–0.82, parchment style with a leather brown frame, opened over the lower left of the view.
- Title line = ship class (19:25:13: an escort carrier class, 19:25:15: "Armed Trawler");
  a side-view grey camouflage silhouette on a **height grid in metres** (5–50 for the carrier,
  5–20 for the trawler, labelled on both sides); data block in two columns:

| Field | Escort carrier (19:25:13) | Armed trawler (19:25:15) |
|-------|---------------------------|--------------------------|
| Length / Beam | 152.0 m / 26.0 m | 48.6 m / 7.5 m |
| Tonnage / Speed | 14055 t / 18 knots | 530 t / 12 knots |
| Draft / Mast | 8.2 m / 33.9 m | 2.5 m / 18.5 m |

- Right edge: an **X** close box at the top and a column of buttons: crosshair/target, left arrow, right arrow, a circle with
  a back arrow, and one empty slot; the cursor hovers the left arrow in 19:25:15 (the page changed
  from the carrier to the trawler, so arrows flip through ships, our note).
- **Confirms** the manual (silhouette on grid, length/speed/draft/mast data, close box, button
  column). **Differs:** buttons are arrows, not "brackets at the lower right corner of the
  cover"; the page shows a single ship per page.

## Attack map / torpedo computer (19:25:21, 19:25:24)
Title label ATTACK MAP (the manual's TDC station). Background: pale blue chart paper filling the
whole frame; **no grid**.

- **Chart contents:** the own boat as a small dark stripe at (0.35, 0.305), a **red line** from it
  running up and right off the top (the firing solution, per manual), a **green line** to the right
  ending with the label `00:30` (our note: own track/time marker), a small olive mark on the green line.
  Scale bar "100 m" at x 0.045–0.09, y 0.585. Top left: a pale paper note (x 0.01–0.22, y 0.01–0.19)
  with a faint heading ending in a sea-area name and **three lines `I: T I (G7a)`, `II: T I (G7a)`,
  `III: T I (G7a)`** (tube number and torpedo type). A top tool strip is slid up with only its
  bottom edge visible at x 0.46–0.58 (y 0–10) and a tab (same trick as the navigation map).
- **Top-right dark panel** (x 0.60–1.00, y 0.00–0.11): red **FIRE** button with label, and three
  tube lamps I, II, III; at 19:25:21 lamp I has a green ring, II green, III red-orange (loading);
  at 19:25:24 lamp I yellow-ringed (selected) green, II green, III red.
- **Right dial column**, top to bottom:
  - **DEPTH** dial (centre x 0.78, y 0.24, about 255 px): scale 0 at top, 5, 10, 15, 20, 25 anticlockwise, pointer between 0 and 5 (about 4), a small triangle at the top.
  - **SPEED** rotary switch (x 0.92, y 0.17), positions S, M, F (our note: slow, medium, fast).
  - **PISTOL** rotary switch (x 0.92, y 0.30), positions I and M (impact, magnetic).
  - **TUBE SELECTION** dial (x 0.78, y 0.47, about 250 px): dark plate with a red arrow handle in a slot, marked I, II, III around the rim; handle horizontal at 19:25:21, vertical at 19:25:24; with a small **T / S** two-position switch beside it (our note: single/salvo).
  - **SPREAD ANGLE** dial (x 0.92, y 0.47): scale "Grad" 0–20 with a pointer at about 5.
- **Bottom dial row** (y 0.70, about 245 px each): a first dial partly covered by the event camera (visible scale 30–120 and a green/dark band with the German word for bow and right: "Bug Rechts"), **RANGE** (scale in **hm**, numbers 3–10 and 20–100, red index at the top), **ANGLE ON BOW** (a half red / half green face, 30–180 on each side, pointer up), **SPEED** (scale 5–55, labels "Vg sm / Std", pointer near 30). To the right: a small round dark-red button (x 0.69, y 0.63) (our note: input switch), then the **GYROANGLE** double dial in a white-rimmed black plate (x 0.71–0.99, y 0.61–0.83): left dial with 0–360 and a pointer at about 340–350, right dial with 0–9 fine scale. Every dial has a small black label plate under it with the name.
- **Event camera inset** at lower left with a torpedo in the water (blue torpedo with a wake) at 19:25:21 and 19:25:24.
- Log (19:25:21): `WE: Firing tube 3, sir!` then an orange `SO: Sound contact, sir! Warship Moving Fast Moving away! Bearing 302! Long range!`.
- Boat state: 5 Kts, 0 Port, 8 m.
- Compared with the manual: the dial set **confirms** (bearing, range in hm, angle on bow, speed with an inset torpedo-speed scale, depth 0–25, pistol I/M, speed S/M/F, spread angle, tube selection knob, gyro angle as **two dials**, FIRE button, tube lamps). **New:** a red "firing solution" and a green time-stamped line; tube type list note; **three** tube lamps for this boat (manual screenshot had five); the map has no visible grid or unit symbols (no contacts in view). **Not observed:** zoom/map-helper buttons (hidden strip), salvo switch details.

### Salvo and single on the TDC page (2026-12-13)
Observed by an agent playing the original stock game (2026-12-13), from the observer's two
screenshots of the TDC page (Type VIIC, five tubes; switch at T, then at S):
- **Single (T):** knob plate label **TUBE SELECTION**; the face's marks are I (bottom), II
  (lower left), III (left), IV (upper left), V (top), nothing on the right half; handle down
  at I. Of the five FIRE-panel lamps only I wears the white ring; all five lamps are grey.
  The mission carries no torpedoes (the observer, 2026-12-13), so grey is the lamp of an
  empty tube.
- **Salvo (S):** label **TUBES SELECTION**; the face lists combinations at the same places,
  going clockwise from the bottom: "I, III, II, IV" (bottom), "I, II, IV", "I, III, IV",
  "I, IV" (upper left), "II, III" (top), "I, III" (upper right), "II, IV" (right), nothing
  at the lower right; handle down at "I, III, II, IV". Lamps I–IV wear the white ring, V not.
  These are the VIIC's `[Salvo]` rows 1–7 in key order, each written as listed (`1=1,3,2,4`
  → "I, III, II, IV"); the dial's angles (`DialVal=-202.5,158.5` over `RealVal=0.5,8.5`)
  put position 1 at the bottom, 5 at the top, 8 at the lower right.
- **Attack map:** single: one green solution track from the boat with a run-time mark
  (00:30); salvo (spread dial at 5): four tracks fanning out from the boat along the same
  bearing.

## Crew and damage management (19:25:26)
Title label CREW/DAMAGE MANAGEMENT. Background: pale blue-grey blueprint-style drawing of a boat
(texture) filling the frame.

- **Top left panel** (x 0.05–0.33, y 0.01–0.26): a heading "damage control team" (overlapped by
  the title label), a thin bar, a row with one large portrait slot (empty silhouette) and eight
  smaller crewman silhouettes, the text "assigned to", and a small boat side silhouette (white
  strip with compartments and two small white squares above the tower (external locations)).
- **Top right** (x 0.78–0.97, y 0.05–0.24): a date `September 1, 1939`, the boat's designation and type line (a Type IIA), and "HULL
  INTEGRITY 100 %" in a typewriter font. (The date and boat show the mission/scenario context.)
- **Centre:** a large side-view colour render of the boat's **cutaway** (bow to the right, tower
  slightly right of centre), about x 0.23–0.77, y 0.19–0.36, showing engines, batteries and torpedo area in colour.
- **Compartment row** (x 0.18–0.97, y 0.39–0.58): **seven boxes** left to right with an icon and a name:
  electric engines, diesel engines, stern quarters, command room, sonar radio, bow quarters, bow
  torpedo. (Manual's screenshot had eight incl. a stern torpedo room; this boat has none.)
  Each box has a **green efficiency bar** under its heading, filled to different lengths: about
  40 % (electric engines), none/near none (diesel engines), no bar visible (stern quarters), full
  (command room), about 50 % (sonar radio), near empty (bow quarters), about 15 % (bow torpedo).
  (our note: efficiency state; states are continuous here, not four steps, or only appear so.)
- **Box contents:** the first slot in most boxes is a larger square portrait slot (black silhouette
  when no leader), then small standing figures: a **khaki-yellow** type (officers/specialist) and a
  **light-blue** type (sailors) and dark silhouettes for free slots. Small badges on some figures: a
  gear (engines), a star (bow quarters), a lightning bolt (radio), a torpedo-like badge (bow
  torpedo) – qualification icons (our note). Command room: three portraits tagged **CE**, **NO**,
  **WP** (the same faces as the first three officer portraits) plus three sailors. Sonar radio: slots
  tagged **SONAR** and **RADIO**.
- **Below:** a large empty translucent panel (x 0.28–0.70, y 0.58–0.81) = crewman info area (our
  note: empty because nothing is selected) and a **grid of six small slots** (x 0.70–0.97, y 0.65–0.81;
  three filled with ship-on-waves icons, three empty wave icons) in a panel (external/outside locations, our note).
- **Confirms** the manual's layout: repair team top left, boat identifier and hull integrity top right,
  boat side view centre, compartment boxes row, empty area centre-left, six-slot grid lower right.
  **New:** the exact box names, the date, CE/NO/WP tags, colour-coded crew figures, qualification badges.
- HUD state: 4 Kts, 0 Port, 9 m, clock `13:48`.

## Mission orders (19:25:28)
- Title label ORDERS. **No bottom HUD strip**; only the stations strip at the left edge is visible.
- A desk scene: a cream document page (x 0.05–0.55, y 0.01–0.97) in blackletter-style letterhead
  of a naval high command, a rubber stamp reading "...marine COMMANDER", **Primary objectives**
  with two blue typewritten lines and a status each: "Reach grid AN47 – Incomplete" and
  "Patrol grid AN47 for 24 hours – Incomplete". A paper clip.
- Folder tabs on the right: **Briefing** (y 0.35–0.47) and **Orders** (y 0.62–0.78), a coffee mug, a
  pencil, an old ship photograph, an eraser, a rolled paper, all in a sepia tone; the screen shows the
  "Orders" tab.
- **Confirms** a mission orders station (F8) exists; the manual gave no description, so all of
  this is **new**.

## Radio room (19:25:29, 19:25:30, 19:25:32)
These are 3D views; details in `../presentation/interior.md`. As stations: 19:25:29 is the **hydrophone station**
(round white bearing dial with numbered rim 0–360, pointer from the centre to the upper right at about
60°, red arrow cursor on the dial, a large hand wheel below, a paper clipboard to the right of the
dial, a headphone-wearing operator in front). Confirms the manual's description (large white
bearing dial, hand wheel below, pinned note upper right). Operator and mouse cursor change into
an orange arrow over the dial (the cursor turns **red/orange** over the interactive dial, our note).
No ping button, volume knob or notepad text readable.

## Command room station (3D) and its order menus
See `hud.md` for the officer/category/order menus (19:24:39 to 19:24:51) and the gauge pop-up
(19:24:47). The command room acts as the chief engineer's station: the clickable officer is the
crewman in the peaked cap, speaking to the camera at 19:24:37.

### Every mission opens in the command room (the observer, 2026-12-13)
Every mission opens in the command room (F2), with the crew around the player, who picks a
station from there:
- **Career patrols:** in harbour or the pens. The player usually goes up to the bridge (F4)
  or the navigation map (F5) to take her out.
- **Single missions:** the same, surfaced or submerged, even when a mission placed at depth
  has a target close by. The player goes to the attack periscope (F3).
- **Academy exercises, gunnery and torpedo courses included:** the same as far as the
  observer remembers.
- **Multiplayer:** the same.

Nothing in the mission files sets a starting station (the `.mis` files hold the date,
weather and units); the game itself fixes the command-room start. Ours does the same
(`documentation/game/README.md`, "the command room" at a mission start; `--station` is a
development flag).

## Differences and confirmations summary
- Confirms: station names/order; periscope panel contents (notepad, chronometer, gyro angle, tube lamps, lever, LOCK, FIRE, recognition book, depth scale); TDC dial set; crew screen layout; hydrophone dial.
- Differs: three fore tubes and no stern tube on this boat (manual: four bow plus one stern); recognition book buttons are arrows; astern key list (see overlay); gyro angle appears as a 3-digit counter in the periscope view, two dials in the TDC view.
- New: the slide-in tool strips are visible only as slivers; the 4 compartments' efficiency bars vary continuously; mission orders screen content; keyboard help overlay.

## Install-state signs
No version string, mod logo or overlay seen. Scenario context: date `September 1, 1939`, boat type
the boat's designation and type (a Type IIA) on the crew screen, starting at a home harbour with a "Reach grid AN47" objective. The torpedo
list `T I (G7a)` indicates a plain starting loadout. Nothing marks OAE/GWX content (our note:
looks like stock).

## Attack map marks, T/S and the red button (the observer, 2026-12-15)
Status: Likely (the observer's account).
- The green line is the torpedo's course, not the boat's track: from the boat along the set
  gyro angle, swinging as the solution changes; in salvo mode the end points fan out. The
  `00:30` is the torpedo's running time to the line's end (minutes:seconds). The olive
  marks are the boat's torpedoes in the water, each pointing the way it runs.
- Corrected the same day (the observer withdrew the "intercept lines on lock" account): the
  extra lines are the search pattern of a pattern-running torpedo loaded in the selected
  tube (its straight run, the first turn, the legs back and forth), shown with or without a
  lock as long as such a torpedo is in the tube; with an ordinary torpedo, the plain green
  course line and the `00:30` clock. The whole drawing, green line included, appears only
  once the computer has a firing solution for that end of the boat: with manual targeting
  off a lock fills in the solution and the line shows at once; with manual targeting on a
  lock gives only a bearing, and nothing is drawn until range, angle on the bow and speed
  are entered by hand.
- T/S is single shot against salvo (texts 2750 `T;torpedo`, 2751 `S;salvo`; the switch is
  `[Dial7]` `Name=Salvo_mode`, `RealVal=0,1`, in `data/Menu/cfg/Dials.cfg`). At S the tube
  dial's caption becomes TUBES SELECTION and picks the tubes that fire together; the spread
  dial fans them out. Torpedo speed is the separate S/M/F switch.
- The small dark-red button by the gyro angle is almost certainly the round Autoupdate knob
  on the TDC page: a check box with a green ring in one state and a red ring in the other
  (which is which not known), tooltip text 2247 ("Manual input on/off" stock, "Auto update
  TDC on/off" OAE); it switches between feeding the computer by hand and updating it from
  the lock. The observer's crop of it in both states (local only, not in git).

## Open questions
- Tool buttons of the navigation map and attack map (hidden strips): names, icons, order.
- The other three help overlay pages.
- Which button swaps the compass/rudder, telegraph/knotmeter, fine/gross depth meters.
- The small dark-red button near the gyro angle (above: perhaps the plate that does nothing).
- Colour/threshold semantics of the compartment efficiency bars and the badge icons.
- Hydrophone/radar/radio message/captain's log screens: not shown (only the hydrophone dial in 3D).

## Station keys in a mission started submerged (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, default
realism, 1024×768, a stock single mission with a Type VIIC that starts **submerged at about
12 m**; one shot per key, 4 s after pressing it.

| Key | What it shows |
|---|---|
| (start) | the command room, still dark for the first moments after loading |
| F2 | command room looking forward: the planesmen, depth and pressure gauges |
| Shift+F2 | command room from another spot (free look), periscope column in front |
| F3 | attack periscope: round eyepiece (black here), stopwatch, data panel and controls on the right |
| F4 | the same attack periscope: the bridge cannot be manned submerged, the view does not change |
| F5 | navigation map |
| F6 | attack map with the attack instruments |
| F7 | crew management: cut-away boat with every compartment and its crew |
| F8 | mission orders paper with Briefing and Orders (full screen: the bottom bar is hidden) |
| F9 | radio room (wooden cabinets, a bunk) |
| F10, F11 | still the radio room: deck gun and flak are not available submerged |
| F12 | external free camera at the surface; the submerged boat not in sight. `<` puts the camera beside the own boat, `>` on the next ship; the arrow keys orbit while held. **Superseded by the observer's account** (2026-12-13, `../presentation/external-cameras.md`): F12 alone is the free camera over the fore deck and `,` then gives the ship camera on the boat; where this row differs, the account wins |

In every view but F8 the bottom bar stays: crew portraits, message lines, boat silhouette,
telegraph, rudder and depth gauges and the time-compression box. The surfaced views follow.

## Surfaced bridge, deck gun and flak (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, 1024×768, a
Type VIIC surfaced and stopped in calm weather; positions are screen pixels.

- **F4 bridge**: first person at the tower's front: the UZO column with its binoculars
  straight ahead, the tower rim across the lower third, the bow beyond it; the horizon at
  mid-screen and level. Title "BRIDGE".
- **F10 deck gun** (zoom 1×): first person at the gun, looking forward along the deck; no
  sight frame. A small red translucent cross at the screen centre: four 1-pixel arms 12 px
  long, starting 8 px from the centre. Right, low: the four shell pictures SS, AA, HE, AP
  (AP highlighted: the gun's loaded kind), under them a white bar (x 904..1000, y 580..588)
  and two numbers, "1" in white at the left (rounds ready) and "40" in grey at the right
  (rounds of the loaded kind aboard). Title "DECK GUN".
- **F11 flak**: first person behind the 20 mm gun on the tower's platform looking aft over
  the wake, the ring sight between the shield plates; shells: only AP lit; the numbers
  "40" and "1000". Title "SECONDARY FLAK GUN". F11 again did not change the view (one flak
  gun).
- The horizon stays level in all three.
- Framing (compared 2026-12-13 with OpenSH's renders of the same stations at 1024×768): the
  bridge's UZO column is about 122 px across (OpenSH 130), the tower rim's joint at the
  right at x 735 in both; the deck gun's sight ring at (278, 355) (OpenSH (271, 352)) and
  the deck's right edge at x 688 on y 640 (OpenSH 690). So the deck stations' 75° is the
  horizontal field of a 4:3 screen, not the vertical one of the rooms
  ([../../formats/interior.md](../../formats/interior.md), "Cameras"). The flak view could
  not be compared at first (OpenSH's eye stood elsewhere); compared 2026-12-15 with the
  eye at its `.cam` place ([../../formats/cam.md](../../formats/cam.md), `EditObjPos`):
  the ring sight between the shield plates at the centre, the barrel from the lower left
  away along the view, as observed.

## UZO with a target (2026-12-12)

Observed by an agent playing the original stock game (2026-12-12): stock data, 1024×768, a
Type VIIC surfaced and stopped, a merchant stopped broadside about 900 m ahead.

- The lens shows a dark reticle: a horizontal ruler at y 176 across the whole lens, ticks
  down every 11.45 px (long ticks every tenth), the centre line at x 388 from top to bottom,
  and a vertical ruler at x 216 with ticks to the right at the same spacing.
- Bearing strip (the page's `Compass` item, 304..473 × 198..214): black figures "340 350 0
  10 20" centred on the aim, fading out towards both ends; ticks every 5° below.
- The paper card right: SHIP (class name), RANGE (m), ANGLE ON BOW (e.g. "90Stb"), SPEED
  (Kts), filled before any lock. Below: GYROANGLE counter, FORE TUBES I–IV and AFT TUBES V as
  round green lamps (loaded), LOCK and FIRE knobs, the stopwatch at the top centre.
- L (lock): a small green triangle at the crosshair, on the target's waterline.
- Tube I's lamp has a yellow ring (the selected tube; the shot before Q already shows it).
  Q (open tube): message "Opening tube 1!"; Enter (fire): the lamp turns red.
- The card's tick (accept) passes its data to the torpedo computer; without it the
  computer keeps its previous (or zero) inputs.
- Weapons screen (I in the command room): the boat's side view, an "Auto Loading" tick top
  left, bow tubes and bow reserves right, stern tubes left, external reserves above the
  hull, stern reserves below; G7a drawn silver, G7e yellow; a click on a torpedo opens its
  card bottom left (name, propulsion, speeds, ranges, guidance, notes). The bow room's
  extra reserves sit on red plates.
