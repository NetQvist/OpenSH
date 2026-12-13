# 3D submarine interior (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/<folder>/` (local only, not in git). |

Sources: all 11 shots in `submarine-interior/` (19:24:26 to 19:24:51, all the command room) plus the
three 3D shots in `sub-screens/` (19:25:29, 19:25:30, 19:25:32 radio room; 19:25:34 command
room). Compared with `notes/manual/player-interface.md` (interior and mouse controls) and
`notes/manual/crew-and-damage.md`. HUD details are in `../ui/hud.md`.

## Rooms seen
| Room (title label) | Shots | What |
|--------------------|-------|------|
| COMMAND ROOM, instrument wall | 19:24:26 to 19:24:51 | close view of a wall of gauges with two crewmen |
| RADIO ROOM, hydrophone station | 19:25:29 | close view of a bearing dial station with an operator |
| RADIO ROOM, looking out the door | 19:25:30 | radio set at left, a doorway into the command room, several crew |
| RADIO ROOM, bulkhead | 19:25:32 | watertight door, fuse boxes, wall notice |
| COMMAND ROOM, central corridor | 19:25:34 | a passage with valve wheels, a pipe bundle, two crewmen |

Only two of the manual's rooms appear (command room and radio room); no conning tower, bridge,
torpedo or engine rooms. The boat is small (a narrow single corridor; the crew screen names the type
as a small coastal type, see ../ui/stations.md).

## Command room, instrument wall (19:24:26 to 19:24:51)
Contents (all clearly modelled, texture-detailed):
- **Two engine telegraphs** at the left: the nearer one has a **red rim**, the farther a **green
  rim**; cream face with radial segments, German-language labels in black (left half) and red
  (right half) and a black pointer; the pointer moves when an order is given (stopped at
  19:24:26, swung up to the "flank" segment from 19:24:37). Same face artwork as the HUD speed dial.
- A large cream **depth gauge** (legend "Tiefenmesser", "m. Wasser", scale 0–25) at the centre
  right, about 350 px across, pointer at 4 m the whole time (same value as the HUD readout).
- A **pressure-style gauge** at the top with 0/100…600 markings in black and red (pointer
  moved between shots, our note: a motor/revolution gauge), a second at the top right; a green-rimmed
  gauge with a green-yellow face at the right edge (80–20).
- Two tall **vertical scales** (a pair of column indicators with +9…0 and 0…300 markings and 19…10
  markings, one with a red/white striped rod and a yellow marker band): depth-keeping and
  trim/level indicators (our note).
- A **junction panel** with about 20 white sockets/plugs, a **caged work lamp** at the top (strong
  glow/bloom), pipe bundles, a lower round **brass gauge** and a flat dial lower right
  (a rudder indicator, our note), a **compass** card near the lower middle, a **blueprint sheet**
  on a table (blue line drawings), **steering wheel** in front of the helmsman.
- **Crew:** a **helmsman** seen from behind in a **white cap** with hands on a big wheel, throughout.
  Left: an **officer** in a **peaked cap with an eagle emblem and cockade**, green-grey jacket with a single yellow
  shoulder bar (the Chief Engineer, our note, since he answers with `CE:` log lines).
  Behaviour: at 19:24:26 to 19:24:31 he stands turned away at the telegraphs; at 19:24:37 he steps
  forward to the camera and speaks (mouth open); at 19:24:39 he turns back to the telegraph;
  at 19:24:43 to 19:24:46 he faces the camera, leaning on a rail, with a stern expression
  (the facing happens after the user selects his portrait and gives orders, our note).

### Lighting, colour, detail
- **Colour:** mostly desaturated grey-green steel, cream/yellowed gauge faces with orange and red
  accents, green uniforms, blue-grey sailor clothes, a white cap.
- **Lighting:** one strong warm point light (the caged lamp) with a glow billboard; the rest of
  the scene is dim, soft and shadowy. Shadows are **blotchy and low resolution** (hard pixel
  edges in places, e.g. shadow blocks on the pipe wall and bulkhead). Looks like baked/lightmap
  or low-resolution projected shadows (our note). No sign of real-time reflections.
- **Fade-in:** the first shot (19:24:26) is much **darker** than the next (19:24:28), the same view,
  i.e. the room brightens/fades in on arrival (our note), and the stations strip is collapsed.
- **Level of detail:** very high texture detail on gauges (legible tiny text, e.g. instrument
  legends, rust and scratches), medium-polygon crew heads (faces smooth but with visible facets
  on ears, hats and caps blocky), low-polygon cloth. Hand and fingers are modelled. Crew faces
  match the HUD portraits (e.g. the officer's blond beard and cap matches portrait 1) (our note).
- **Depth cues:** no visible depth of field; mild blur on far gauge text; vignette-free.
- **Mouse cursor:** a small cream arrow; at 19:24:28 it hovers the stations panel icon.

### Camera and view behaviour
- Between consecutive shots the **camera changes continuously**: the command room view slides,
  yaws, and zooms by small amounts (at 19:24:31 the view is shifted left and lower; at 19:24:37 it
  is higher and closer to the telegraph and officer; 19:24:46 is a higher angle looking down at
  the table with the blueprint visible). This is consistent with the manual's "click and hold LMB
  to capture the mouse and rotate the view" (our note: the user was rotating); the field of view
  also seems to vary (wide and close) between shots (our note), but no screenshot shows the control
  itself.
- Perspective: a **wide-angle, first-person** camera standing at head height next to the helmsman,
  with strong perspective distortion at the edges. The 3D view is the **full frame** with the HUD overlaid.
- The view is not locked to a fixed point; panning shows more of the wall and the crew.

### Interactive hotspots indicated
- **Officer** (the peaked-cap man): selecting him from the HUD portrait raises the order menus
  (../ui/hud.md); his model faces the camera and talks while you do so. The manual's "left-click an
  officer: talk / give orders; right-click: take his post" is consistent, but the clicks
  themselves are not visible.
- **Instruments:** no highlight or hover outline is shown on any 3D gauge in these shots;
  the cursor stays an arrow over the depth gauge and telegraph (19:24:26, 19:24:37). Whether they
  are clickable is **not shown**.
- **Door/station hotspots:** none indicated. At 19:25:29 the cursor over the bearing dial is a
  **red-orange arrow** (different from the cream arrow elsewhere), which may mark a clickable
  instrument (our note). At 19:25:32 the cursor is a cream arrow near the electrical box.
- The command-room caged lamp, fuse panel and blueprint sheet have no label.

## Radio room (19:25:29, 19:25:30, 19:25:32)
### Hydrophone station (19:25:29)
- A wall with a dial cluster: at the top left a round **wall clock** (Roman-style numerals 1–12,
  brass case) reading about 10:08; then a red-green rimmed gauge, a **compass card** (N/E/S/W, white
  boss), a **depth gauge** with a green-to-red band (0–260), a **red-rimmed telegraph** (same face art
  as the command room); a smaller dial below the clock; a dark **panel with two meters** and
  small knobs; at the centre a large white **bearing dial** (0–360, tick every 10°, arrow marks
  near 90° and 180° and 0) with a black pointer at about 60°; a **hand wheel** below (a steering-like
  wheel), a **clipboard** with a typed note to the right (the "information" note, text too
  small to read), a rusty lever to its right.
- A **pin-up photo** of a woman in a head wrap at the left, a signature scrawl at its bottom.
- Operator: a seated man with **black headphones**, seen from behind, red-brown hair, hands on the wheel.
- The scene is brighter and greyer than the command room, with soft light from the left; visible
  rivets and corroded fittings.

### View through the door (19:25:30)
- A **wooden door frame** and a thick door at the right; the left shows the **radio set** (a
  receiver with a tuning scale, large black knob, two meters, a second panel of meters, a hand wheel
  with a degree scale, a loudspeaker, a coffee mug, a compass card on the floor-level shelf, a clock).
- Beyond: the **command room corridor** with five or six crewmen (some in light blue-grey,
  one in khaki, one in a dark jacket) at gauges and valves, hanging caged lamps (4–5, with glow),
  a round hatch/periscope well at the end, a large circular overhead shape (a hanging
  seat or cushioned ring, our note). Crew pose in distinct working stances (leaning at panels,
  seated at a station, standing at the periscope well).
- Light falls off to a dark floor; dark and murky, with fog-like depth falloff (distant
  figures dimmer).

### Bulkhead (19:25:32)
- A grey **watertight door** with rivets, a hinge and a handle (rusty), two **fuse/junction
  boxes**, a loudspeaker box with a horn, a small switch, a conduit bundle, a **red lightning
  symbol** and a small black sign with a short German-language high-voltage warning (text visible: starts "ACHTUNG!"),
  a wooden door frame at the right, and the **clipboard** with the same note as in 19:25:29.
- Close-up detail: tiling surface textures at moderately low resolution (the plates look smooth
  and soft); shadow bands across the plate (diagonal dark stripes).

## Command room, central corridor (19:25:34)
- Looking down the corridor: left, a wall of **valves** with hand wheels, **red- and
  green-coloured** (a colour-coded system, our note), two small dials above them
  and a lever panel; centre, a large red hand wheel above a pipe riser with a central
  periscope-like brass instrument mounted on a bulkhead; ceiling pipe bundle; two caged lamps
  (one with strong glow); right, a crewman (back to the camera, in a bleached jacket, leaning) near
  a shelf with folded blue blankets.
- Crew: one in blue-grey with a **sleeve rank chevron** (a V-shaped patch, gold on dark) working
  the valve wall.
- Camera here is lower and further back than in the instrument-wall view, again a wide
  first-person view.
- Navigation: this is reached by a **station key/click** (the HUD changes from 19:25:32 to
  19:25:34; the title label flips RADIO ROOM to COMMAND ROOM). The HUD stays unchanged (6 Kts, 9 m).

## Compared with the manual
- **Confirms:** the HUD overlays a 3D interior with crew; the command room has pipes and gauge
  dials on one side and a crewman seen from behind (p. 12 shot); the radio room has the hydrophone
  dial, hand wheel below, pinned note upper right (p. 26 shot).
- **New:** the two telegraphs (red and green rim), tall vertical level scales, blueprint table, the
  pin-up, the colour-coded valve wall, the stern lightning sign; crew are animated (head turns,
  speaking, walking?) and face the camera when addressed; HUD hover tooltips over 3D.
- **Not shown:** the conning tower, torpedo room, engine room, the periscope screens' 3D origin, door
  hotspots (LMB on door), officer right-click, instrument click effects.

## Install-state signs
None visible: no version string, mod logo, frame counter or capture overlay. The art is
stock-looking (our note, unverified).

## Open questions
- Which 3D objects are clickable and how a hovered hotspot is indicated (no outline seen).
- How doors work (LMB on a door per the manual); none shown.
- Whether crew walk between rooms (only standing/working poses seen) and whether they react to
  alarms.
- Whether shadows are baked or dynamic (look low-res, no motion evidence).
- Field-of-view limits and the rotation/zoom limits of the free-look.
- Exact identity of the several gauges (revolutions, trim, level) in the command room.
- The hidden hydrophone controls (volume, ping) in the radio room 3D scene.
