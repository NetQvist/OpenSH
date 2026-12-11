# Main player interface and moving around the boat

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, printed pages 12–15 (sheets 7–8) and 27–28 (sheets 14–15, external camera part only; the Chief Engineer orders on p. 28–29 live in `officer-orders.md`), read 2026-12-11. Paraphrased, not copied. Screenshots in this section are small, greyscale reproductions; only layout is describable. |

The in-patrol HUD is present on almost every screen of the game ("on-screen in almost every
menu"). Its purpose, as the manual frames it: the captain must move from station to station,
watching running parameters, the tactical situation and the crew's state, so all vital
functions are kept within reach. Elements (p. 12): Quick Controls panel, Messages log,
Stations panel, Officers panel, Stealth meter. Key bindings are collected in `controls.md`;
only behaviour is recorded here.

## Screenshot on p. 12
A command-room interior view with the HUD drawn over it: banks of pipes and gauge dials on the
left, large round pressure-style gauges at upper right, a crewman seen from behind in the
middle. Along the bottom edge: a row of small square station icons at the lower left, a block
of text lines (the messages log) in the middle, and three round dials at the lower right (the
quick controls panel). (Layout only; labels are not legible.)

## Quick Controls panel (p. 12–13)
Holds the most common commands and instruments for manoeuvring: speed, direction, depth.
Each of the three sections has a **button in its lower left corner** that switches the section
between two instruments serving the same purpose.

| Section | Instrument A | Instrument B |
|---------|--------------|--------------|
| Speed | Engines Telegraph: requests a regime from the Engine Room | Knotmeter: set a particular speed for the engines to meet |
| Direction | Rudders indicator: click to set the rudders to a position | Compass: click to request a new direction relative to the current one; the Chief Engineer carries it out |
| Depth | Fine depth meter, scale up to 25 m | Gross (coarse) depth meter for depths beyond 25 m |

### Speed (p. 12)
- Telegraph = regime request; knotmeter = numeric speed request.
- The Engine Room may be unable to meet the request: running on electric engines, damage and
  an insufficient crew are named as examples (other causes possible).

### Direction (p. 13)
- Two ways to turn: (1) click the rudders indicator and set the rudders; (2) click the compass
  and request a heading relative to the present one.
- Method 1: use it to start a turn whose rate depends on the rudder position and which runs
  for an indefinite time (until countermanded).
- Method 2: use it when a turn of a precise size is wanted; it is executed at a fixed turn
  rate, which is the maximum for the current conditions.
- A **magnetic compass** showing the current heading sits at the top of the panel, in the
  direction section.
- Hint: turning needs a minimum speed or the rudders have no effect; the faster the boat,
  the faster it turns.

### Depth control (p. 13)
- Depth changes are requested by clicking on the depth meter.
- Fine version (scale to 25 m): for changes near the surface, i.e. going to periscope depth,
  going to snorkel depth, or surfacing. These important depths are **clearly marked on the
  instrument**.
- Gross version: for anything deeper than 25 m.
- Both versions show the depth of the **keel**, so the lowest reading is about 4 m (surfaced).
- Hint: changing depth works even at zero speed (ballast tanks and compressed air), but is
  best done with some speed so the dive planes help.
- Each boat has a **maximum operational depth**, marked in **green** on the meters. Going
  deeper is risky, though sometimes worthwhile to avoid detection or depth-charge attacks.
  Reaching the **red** section invites pressure-hull failure (the manual says "disaster").
- (Related, from the damage section p. 24, outside this file's range: hull damage that cannot
  be repaired on patrol lowers the safe depth; see `crew-and-damage.md`.)

## Time compression and clock (p. 13)
- Settable from **x1 to x1024**; described as essential for long journeys.
- Values **above x32** can be set only in the **Navigation Map** station.
- Compression **drops automatically** to lower levels in various situations, with close
  proximity to other ships or land given as examples.
- A clock is part of this section (heading says "Time Compression and Clock"); the text does
  not describe its appearance or format (open question).

## Messages log (p. 14)
- Reports from officers and crewmen are appended to it.
- Each entry has three parts: the time of the report, the function (role) of whoever made it,
  and the report text.
- Selecting an officer in the Officers panel **highlights** that officer's reports in the log.
- Screenshots (p. 12 etc.) show it as several lines of small text at the bottom centre, each
  line starting with a time stamp.

## Stations panel (p. 14)
A quick, mouse-driven way to travel straight to a section of the boat or a game screen: click
the icon. Listed top to bottom (so a vertical column of icons):

| # | Destination | Key |
|---|-------------|-----|
| 1 | Command Room | F2 |
| 2 | Attack Periscope | F3 |
| 3 | Bridge | F4 |
| 4 | Navigation Map | F5 |
| 5 | Torpedo Data Computer | F6 |
| 6 | Crew and Damage Management | F7 |
| 7 | Mission Orders | F8 |
| 8 | Radio Room | F9 |
| 9 | Deck Gun | F10 |
| 10 | Flak Gun | F11 |
| 11 | Free Camera | F12 |

- Position on screen: p. 24–25 call it the "upper-left side of the game screen" (when telling
  the reader to select the Deck Gun / Flak Guns icons), while p. 15 mentions "interface
  buttons in the upper right corner" for moving around. The p. 12/24/25 screenshots show a
  row of small icons at the bottom left. Inconsistent in the manual; see open questions.
- Orders for the individual stations are in `officer-orders.md`; station functions in the
  other files of this folder.

## Officers panel (p. 14, 28)
Most important crew members, left to right: Chief Engineer, Navigator, Weapon Officer,
Sonarman, Radioman, Watch Officer. Described as being at the lower left of the screen
(p. 24–25: the Watch Officer is the right-most of them).
- Note in the manual: the people shown are those **currently assigned** to those stations via
  the Crew Management interface, not necessarily the most expert men for the job.
- **Left-click** on an officer: selects him; opens his primary orders level and highlights his
  messages in the log.
- **Right-click**: instantly moves you to his station, to supervise him or manually take over
  some of his tasks.
- The same left/right distinction works on the officer's body in the 3D view (p. 28):
  left-click = talk / give orders, right-click = take his post and do the job yourself.
- Orders per officer: `officer-orders.md`.

## Stealth meter (p. 15)
A single icon showing the overall stealth factor, i.e. how detectable the boat is **right
now**. Factors (all stated qualitatively; no numbers given):

| Factor | Effect |
|--------|--------|
| Speed | faster propellers = more noise = easier detection by hydrophone |
| Height | the higher the silhouette above water, the easier visual or radar detection |
| Weather | high waves make the silhouette harder to notice |
| Light level | darkness hides you from the enemy as well (until a flare is lit) |

- Colour-coded: **green** = fairly safe, **red** = very bad (intermediate colours not stated).
- Note: it only shows detectability; it does **not** say whether anyone has actually detected
  the boat.

## Boat interior and stations (p. 15)
The manual states the aim is to immerse the player as a U-boat commander while giving quick
access to the vital stations. On **every** boat type these stations can be visited:

| Area | Stations |
|------|----------|
| Command Room | Chief Engineer's station; Attack Officer station; Navigator station; Observation Periscope; Damage and Crew Management interface |
| Conning Tower | Attack Periscope |
| Radio Room | Radio station; Sound station; Captain's Log |
| Bridge | UZO; Deck Gun; Flak Cannons |

Three ways to move; the manual recommends mixing all three:
1. **3D interior with the mouse** (the preferred method):
   - LMB on a door: enter it.
   - RMB on an officer: go to his station.
   - LMB on an officer or instrument: interact with him/it.
   - Click and hold LMB: capture the mouse and rotate the view.
2. **Interface buttons** in the upper right corner (faster).
3. **Keyboard shortcuts** (faster).

(Other stations described elsewhere in the manual but outside this range: radar station,
hydrophone, radio messages, captain's log on p. 26–27; see `sensors-and-radio.md`.)

## External (free) camera (p. 27–28)
Reached with the Free Camera icon / F12 (p. 14).
- Total freedom of movement in the scene.
- Limits: up to **50 m above sea level** and down to **300 m below sea level**.

Standard camera controls (p. 27):

| Action | Key |
|--------|-----|
| Rotate left | Left cursor |
| Rotate right | Right cursor |
| Move forward | Up cursor |
| Move back | Down cursor |

Alternative control mode (activated by a left-click in the view):

| Action | Key / device |
|--------|--------------|
| Pan left | Left cursor |
| Pan right | Right cursor |
| Move forward | Up cursor |
| Move back | Down cursor |
| Look / view control | Mouse |

Available in both modes (p. 28):
- Raise camera: Home. Lower camera: End.
- Cycle the camera through the units visible in the scene: Shift + "," cycles up,
  Shift + "." cycles down.
- In the **Cycle Units** mode the camera cannot be moved freely away from the viewed unit.
- (Our note: the manual does not say how Cycle Units mode is left, or what "up/down" ordering
  of units means.)

## Open questions
- Exact on-screen position of the Stations panel (upper left per p. 24–25, upper right per
  p. 15, bottom-left per screenshots) and of the officer icons relative to it.
- What the clock looks like and where it sits; how time-compression steps are chosen (power of
  two ladder x1..x1024 assumed, not stated) and which situations force a drop.
- Colour steps of the stealth meter between green and red, and whether it has a numeric value.
- Which keys switch between the paired instruments (only the on-screen button is described).
- Whether the compass-request method has an explicit confirm step.
- How Cycle Units mode is entered/left, and whether the 50 m / 300 m limits apply in that mode.
- Depth values marked on the fine meter for periscope and snorkel depth are not given here (the
  Chief Engineer text gives the snorkel operating depth as 10 m).
