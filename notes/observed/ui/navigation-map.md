# The navigation map (F5)

| | |
|-|-|
| **Status** | Confirmed for what the screenshots show; measurements ours; interpretations Likely (marked "(our note)") |
| **Provenance** | observed by an agent playing the original stock game (2026-12-12); stock data, set-up below. |

Observed by an agent playing the original stock game (2026-12-12): stock data, 1024 × 768,
time compression 1×, single missions set up for this with a Type VIIC surfaced and stopped.
Two places: the open North Atlantic, and the German Bight in grid square AN95 (about 25 km
north-west of Wilhelmshaven, the Frisian coast in view). Screenshots (local only): the
zoom series `z0`..`z6`, the tool drawer `t0`, the tools `t1`..`t4`, course plotting
`w1`..`w7`, and the career start `c25` (`../career/career.md`, `stations.md`). Measurements are ours,
from the screenshots' pixels; interpretations are marked "(our note)".

## Screen and opening
- The chart sits in a page frame above the usual bottom bar: two thin black lines 3 px
  apart, the outer at x 12 and 1011, y 28 and 627, the inner at x 15 and 1008, y 31 and 624
  (our measurement of `z3`). The chart (sea, land, grid) stops at the outer line; outside
  it the plain paper shows. That is the `Maps.cfg` "effective map" (`MajorSqrs × MinorSqrs ×
  PixPerUnit` = 1000 × 600 centred in the 1024 × 656 `Resolution`; the rest is "map border",
  the file's own comment).
  The title `NAVIGATION MAP` shows once, in the HUD's small dark box at the top left, for a
  moment after opening.
- The mission opens with its course for the boat already drawn: a thin dark line from the
  boat to a flag labelled `N/A` over `102KM` (one leg due east; `z3`, `z5`, `u1`). The flag
  is a staff about 12 px high with a hollow, outlined pennant at its top.
- Under the bottom bar the paper's plain colour shows through the bar's dark translucent
  panel (about 97/102/95; the bar's top strip about 48/51/47).
- The map opens centred on the own boat (x 512, y 328) at the 125 km scale (`Maps.cfg`
  `InitialZoom` 500 m per layout pixel).
- The wheel zooms about the cursor, one data zoom level per notch.
- Scale bar at the lower left, x 27..277, y 605: always 250 px (one major square of the
  fine net), in five steps labelled in whole units: `0 25 50 75 100 125 KM` (500),
  `0 3 5 8 10 13 KM` (50: halves rounded up), `0 1000 .. 5000 M` (20), `0 250 .. 1250 M`
  (5), `0 50 .. 250 M` (1), `0 500 .. 2500 KM` (10 000). Metres below a 10 km bar.

## Look
- Sea: light blue in shallow water (North Sea about 145/190/200, northern North Sea
  131/177/189), a deeper blue in deep water (open Atlantic about 97/144/157).
- Land: pale cream on lowland (about 216..232/217..234/185..210) with relief shading,
  darker on hills (about 189/186/148). Coastlines are blocky at the close zooms.
- Ports: a dot and the name in blue (57/60/252 at the letters' cores): Wilhelmshaven,
  Hamburg, Kiel, Flensburg, Kristiansand. Southend and Dover are red (enemy ports).
- Own boat: a black ring with a short line, inside a blue ring at the far zooms (blue
  60/60/250); closer in only the black ring, the course line leaving it. A short fading
  grey line trails from the ring (our note: astern).
- Friendly ships: small blue symbols (a square with a tick, a diamond) with the same
  fading line.
- Grid lines one pixel wide in dark green (solid 40/108/80): the two-digit squares at about
  a quarter strength, the blocks of nine (every third line) at about half, the large
  squares' outlines solid. Large-square letters black, two-digit labels grey. No
  latitude/longitude graticule; the prime meridian is drawn in translucent blue
  (z1, z2) and a red horizontal line in z0 (our note: the equator).

## Zoom levels and what the grid shows
| Scale bar | m per layout px | Grid |
|---|---|---|
| 10 000 KM | 40 000 | The world; squares on the Atlantic side only. |
| 2500 KM | 10 000 | Large squares outlined with their letters at their centres (AD..AG, AK..AO, BD..BH, CE..CK, CN, CO, DH, DJ). Some squares are filled with the two-digit net, many are not; outlines step along coasts. |
| 500 KM | 2000 | Letters once per large square (`AN`), two digits at each square's centre. |
| 125 KM | 500 | Each square's whole name at its centre (`AN95`). |
| 25 KM | 100 | The square's whole name, lines far apart. |
| 50 KM (`0 10 20 30 40 50 KM`) | 200 | Squares far apart, a smooth coast (`w6_labels_after_60s.png`). |
| 5000 M, 1250 M, 250 M | 20, 5, 1 | No squares: a fine net of thin dark lines 50 px apart (every fifth darker, about 23 % and 54 % of 30/40/45), no labels. It moves with the chart. |

At 13 km (50) the squares' labels still show (the protractor shot).

## The grid square AN
Labels at the 500 km scale (60 px per degree, x 461 = 6.5° E, y 349 = 53.7° N) and at
the 125 km scale (240 px per degree): the rows 41 42 43 31 32 33 / 44 45 46 34 35 36 /
47 48 49 37 38 39 (north of 56.4° N, 1.8125° wide), then 52 53 61 62 63 91 92 /
55 56 64 65 66 93 94 / 58 59 67 68 69 95 96 / 72 73 81 82 83 97 98 / 75 76 84 85 86 99 09 /
78 87 88 89 (1.5° wide). Lines on round values: 6.5, 8.0, 9.5° E; 54.6, 53.7, 52.8° N.
The layout and what we fill in: `notes/content/world/naval-grid.md`.

## The tool drawer and tools
- A grey tab hangs from the top of the chart a little left of centre. Moving the cursor
  onto it lowers the drawer at once (`e0_drawer_opens_on_hover.png`: a click on the tab
  lands on the first button, Zoom in). Ten grey buttons with tooltips: Zoom in, Zoom out, Plot course, Ruler, Compass, Marker,
  Protractor, Eraser, Clear map, Tool helper. The drawer stays down while the cursor is over
  it; Zoom in zooms about the view's centre.
- A chosen tool stays in hand, the cursor showing the tool's picture, until another is
  chosen; a right click puts it down. With no tool, a left drag pans the map; a right click
  changes nothing.
- Drawings are red while being made; earlier ones turn black with grey writing.
- Ruler: a drag (or two clicks). `0.0` at the start, the length in km at the end (`43.5`),
  a small labelled dot every scale-bar length along the line (see below). Red 136/18/18.
- Compass: a drag from the centre. A red circle, a radius line with an arrowhead at the
  rim, the radius in km written left of the centre (`4.7`), a small cross at the centre.
- Protractor: three clicks; the first is the corner, the second ends the first arm (an
  open arrowhead), the third the second arm (also arrowheaded). The angle at the corner
  (`63°`) with a small mark.
- Marker: a small black X with a red `Mark 1` beside it, no time.
- Clear map (`w7`): the plotted course stays (its flags, labels and legs still drawn
  after it). Eraser and Tool helper: not settled by the shots (the view shifted between
  the steps; the helper showed nothing 2 s after it was chosen).

## Plotting a course
- With Plot course in hand each click lays a waypoint: a small flag at the point, the
  distance beside it (`204KM`) and the time over that (`N/A` while stopped, else `hh:mm`
  still to go at the present speed: `33:10`, later `08:10`). Legs are thin black lines.
- New waypoints are added after the end of the existing course, even a click right on the
  boat (`w3`, `w5`): with the mission's course one leg 102 km east, four clicks a few
  hundred metres from the boat read 204, 206, 207 and 209 km (out to the old waypoint and
  back); a click on the boat icon read 204 km, two more 230 and 255 km. There is no way
  seen yet to start a fresh course at the boat.
- While sailing the labels count down (`w4`, `w6`): after the order to follow and ahead
  standard, 08:00/201 KM, 08:10/203 KM, 08:10/204 KM, 08:10/206 KM; after 60 s at ahead
  standard 08:10/203 KM, 09:10/230 KM, 10:10/255 KM. Distances shrink as the boat goes on
  and times shrink as it gathers way; the pairs fit one steady speed of about 25 km/h
  (our note: time still to go = distance along the course / present speed). Barely moving,
  a label read 92:10 for 204 km (`w5`), so "N/A" means stopped, not slow.
- The newest waypoint gets a grey translucent compass card round it (about 45 px radius),
  its eight points written turned about (S at the top, N at the bottom, E left, W right, SE
  top left), a dash at each point, a ring of small dots inside and a larger dot between each
  two points; its flag and text are red while laid (`w1`). The labels are turned along the
  ring and never stand upside down: S at the top and N at the bottom upright, E and W on
  their sides with the letter's top outward, the four others at 45° (re-read from `w1`
  enlarged, 2026-12-14).
- A right click ends the plotting: "NA: Following plotted course!", then, the boat lying
  stopped, "CE: Ahead standard".
- A drag starting on a waypoint with no tool pans the map; the waypoint stays.

## Second pass (same play, more shots)
- The chart's raster is the page's 1024 x 656 layout rectangle from the top left (the boat
  at its centre, x 512, y 328); the page frame hides its edges, so the bar is 250 px at
  1024 wide.
- Ports are the campaign's naval bases under their own names (`Southend`, `Kristiansand`),
  not the location list's spellings; none show at the 2500 KM scale, all from 500 KM down.
- No coast line is drawn at any scale; the land edge is only the colour change, one pixel
  steps close in. Grid lines are crisp one-pixel lines: about 25 % cell lines, 48 % block
  lines, outlines strongest.
- Grid squares at the world scale: AD..AG in the arctic row, no AA..AC, no Black Sea
  squares; BG and BH are outlines with letters only (no net). Two-digit numbers show only
  in AN at the 500 KM scale; the neighbours' nets (AO) show without numbers. The world
  view also draws the equator as a thin dark red line, the prime meridian dark blue (about
  47 % and 50 %).
- The own boat has no hull outline even at 250 M: a ring. At the far zooms a thin grey
  ellipse lies round the blue ring (not copied).
- Contacts (merchant, enemy): a small hollow square in the side colour with a short line
  trailing astern, no vector ahead; with "No map contact update" ticked nothing is drawn.
- Ruler: pressing and releasing after a drag leaves the far end following the cursor
  (the length changes as it moves); the next click ends it. `0.0` and the length are
  written right-aligned above their points, small crosses at both ends.
- Ruler, long lines at four zooms (observed by an agent playing the original stock game,
  2026-12-12): small red dots, each labelled with its distance, sit one full scale-bar
  length apart (125, 25, 5 and 500 km at the four scales), always about 250 px on screen;
  at the closest zoom that is every five 1 km squares, at the others the dots do not line up
  with the grid. A line shorter than one step shows only `0.0` and the total; no dot was
  seen right at the end. (This corrects the earlier "every 50 km" reading: at the 25 km
  scale the dots fall at 25, 50, 75 km.)
- With any tool in hand a drag never pans. A marker dragged leaves its mark where the
  button comes up; marks are numbered, the newest label red, older grey; the eraser removes
  a mark by a click on it, not by dragging over it; Clear map removes the marks.
- Waypoint labels: thin pencil face, black while plotting, grey once it ended.

## Contacts and "No map contact update" (`c1`..`c5`)
Observed by an agent playing the original stock game (2026-12-12): an enemy merchant about
500 m ahead crossing at 7 kts shows as a small red square with a short red heading line
from a corner, moving with the ship; friendly ships are blue. With "No map contact update"
ticked (realism 29 → 41 %) no contact symbol is drawn at all, at 15 s to 3 min, though the
messages report the ship; the boat's ring and course line stay.

## Editing the course and the compass (the observer, 2026-12-15)
Status: Likely (the observer's account). The observer's first account of the right click
and of a click on the boat was corrected the same day: the agent's shots above stand.
- A right click while plotting ends the plot and puts the route into effect ("Following
  plotted course!"; a stopped boat rings up speed by herself, ahead standard in the agent's
  run). Outside plotting a right click on the map goes back to the previous view and
  deletes nothing.
- A left click on the boat with the plot tool neither adds a waypoint on her nor closes the
  route: it selects the boat's own mark as the selected point, like any waypoint. The
  observer's habit: lay the points, click the boat, right-click to finish. Whether the
  route is followed when the plot is finished with another point selected is not seen.
- A waypoint is moved by clicking it and dragging; the line follows live. Del removes the
  selected waypoint; Shift+Del clears the route except the boat's own starting point, which
  cannot be deleted.
- With a waypoint selected, a plain click discards every point after it and lays the new
  one; Ctrl+click inserts the new point and keeps the rest (the help's insert-waypoint line).
- No confirm step: finishing the plot gives "Following plotted course!", and a stopped boat
  rings up speed by itself. At the end "Last waypoint reached!" (text 4723); the boat then
  holds her last course and speed (not checked closely).
- The heading dial is immediate: a click sends the order to the helm ("New course ...
  degrees!") and the rudder moves at once; the rudder and depth dials alike. In the data the
  heading dial is `[Dial22]` of `data/Menu/cfg/Dials.cfg` with `Cmd=Set_course,Crew` and
  `Dynamic=Yes`; the boat's dials carry no `CmdOnDrag`, the torpedo and TDC dials do. A
  compass course is a one-off heading apart from the route, which stays on the map until
  "Return to course".

## Not seen yet
- What the Eraser removes; whether finishing the plot with a point other than the boat
  selected starts following.
- The patrol area at a career start; a warship contact; a contact not seen for a while;
  marking a contact by hand with the option ticked.
