# Always-present HUD (as observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/<folder>/` (local only, not in git). |

Screens: `submarine-interior/` (11 shots, 19:24:26 to 19:24:51) and `sub-screens/` (15 shots,
19:24:53 to 19:25:34). Timestamps below are `HH:MM:SS` from the file names, all on 2026-12-11.
Compared against `notes/manual/player-interface.md`, `notes/manual/controls.md`, `notes/manual/attack-stations.md`,
`notes/manual/sensors-and-radio.md`, `notes/manual/crew-and-damage.md`. Fractions are of 1920×1440 (x to the right, y down);
they are read off the screenshots and good to about ±0.005.

## Overview
The HUD is drawn over the full 4:3 frame on every station screen except the mission orders
screen (19:25:28), which has no bottom strip. It has four parts:

| Part | Region (x, y fractions) | Always visible? |
|------|--------------------------|------------------|
| Station title label | x 0.045–0.17, y 0.00–0.03 | no: a few seconds after each change of station (below) |
| Stations panel | x 0.00–0.01 collapsed / 0.00–0.04 expanded, y 0.00–0.63 | collapsed strip always; expands on hover |
| Bottom strip (officers, log, stealth-style silhouette, quick controls, time) | x 0.00–1.00, y 0.83–1.00 | all screens but orders |
| Pop-ups on top (order icons, tooltips, status gauges, event camera) | various | on demand |

## Station title label
- Top-left box (about 235×45 px) with the screen name in a light, slightly condensed upper-case
  sans font: COMMAND ROOM, RADIO ROOM, NAVIGATION MAP, ATTACK PERISCOPE, ATTACK MAP,
  CREW/DAMAGE MANAGEMENT, ORDERS (note: the torpedo-computer screen is titled ATTACK MAP).
- Semi-transparent dark box on 3D scenes; plain text over paper screens.
- The box hugs its text: on the navigation map at 1024×768 (observed by an agent playing the
  original stock game, `navmap/z3_start_125km.png`, measured 2026-12-14) "NAVIGATION MAP"
  sits in a box from x 46 to about 170 (124 px; the menu layout's box item is 200 px wide),
  the text from about 49 to 167, so about 3 px in on each side.
- **Text metrics of the title** (observed by an agent playing the original stock game:
  twelve 1024×768 `stations/` shots of 2026-12-13 and the navigation map shot above,
  measured 2026-12-14 against the glyph rectangles of the layout's font 13, the 18-px
  condensed face): the text's ink is exactly as wide as its glyph rectangles laid side by
  side, with no letter spacing: `BRIDGE` 44 px = 44, letters touching (`ND`, `AV`); a space
  is 6–8 px (gaps between words 9–10 px at half brightness, totals less glyphs: COMMAND
  ROOM 7, ATTACK PERISCOPE 7, RADIO ROOM 6, DECK GUN 8, SECONDARY FLAK GUN 7.5 each,
  NAVIGATION MAP 8 with the faint edge columns counted). The face's digit `0` is 8 px wide.
  Confidence: Confirmed for the advance (no spacing), Likely for the space (8 px).
- **Shown for a few seconds after each change of station**, then gone (re-checked
  2026-12-13 on the top-left corner of all 26 shots): command room 19:24:26 and :28 there,
  :31 gone; navigation map :53 there, :56 gone; attack periscope 19:25:00 there, :05 gone
  (the launched-torpedo icon later shows at the same place, 19:25:15); attack map :21 and
  :24 there; crew :26, orders :28, radio room :29 and :30, command room :34 there (the
  first shots after each switch). So it stays up at least about 3 s and is gone within about
  5 s of the switch; no fading state was caught. The later interior shots
  (19:24:37–:51) show none.

## Stations panel (left edge)
- **Collapsed** (19:24:26, 19:24:31, nearly every shot): a thin strip about 20 px wide (0.01) and
  900 px tall (0.63) hugging the left edge, showing only slivers of the icons (dark with white
  line art).
- **Expanded** (19:24:28, mouse over it): a vertical column about 75 px wide with **11 square
  icons** at pitch 80 px, y 18 to 895 (0.01–0.62). Icon order top to bottom (identified from
  pictograms; the first is confirmed by its tooltip): 1 Command room (tooltip text "Command
  room"), 2 optic/periscope instrument, 3 ship on waves (bridge, our note), 4 chart (navigation
  map), 5 bank of round dials (torpedo computer), 6 wrench and men (crew/damage), 7 papers
  (orders), 8 curled device (radio room, our note), 9 deck gun, 10 flak gun, 11 eye (free
  camera). This matches the 11 entries and order of the manual's Stations panel list.
- The current station's icon has an orange outline (19:24:28).
- Tooltip: a small bordered box with the destination name appears beside the hovered icon
  (19:24:28 "Command room").
- **Confirms** the manual's "upper-left side of the screen" (p. 24–25) over the "upper right" (p. 15)
  and over the lower-left screenshots. **New:** it is a vertical column, auto-collapsing to an
  edge strip.

## Bottom strip
Height about 245 px (0.17), top edge at y ≈ 1195 (0.83). Over 3D scenes it is near-black and
partly transparent (scene shows faintly through). Over light paper screens (19:24:53 navigation map,
19:25:26 crew screen) it turns a grey-teal, i.e. it is a translucent dark overlay, not an opaque
bar. A thin vertical divider sits at x ≈ 0.275 (between officers and log) and at x ≈ 0.675 (between
log and dials).

### Officers panel (x 0.005–0.27, y 0.92–0.99)
- **Six portrait tiles**, each about 78×105 px, pitch 87 px, left to right at x ≈ 0.005, 0.05, 0.095,
  0.14, 0.185, 0.23. Colour face portraits: 1 an older cap-wearing man (Chief Engineer, our note),
  2 a cap-wearing man (navigator, our note), 3 a bald man, 4 a man with headphones, 5 a man with
  headphones and glasses, 6 a **black silhouette** (empty/unassigned post, our note).
- Order, headphones on 4 and 5, and the empty sixth match the manual's list (Chief Engineer,
  Navigator, Weapon Officer, Sonarman, Radioman, Watch Officer); the empty watch-officer slot is
  plausible for the boat shown (our note).
- The **selected officer has a gold/yellow frame** (portrait 1 in 19:24:39 to 19:24:47; portrait 2
  in 19:24:51; portrait 3 in 19:24:53 to 19:25:21, then none selected from 19:25:24 on).
- **Order menu (new):** selecting an officer shows, directly above the portraits (y 0.87–0.91),
  a row of 4–5 small square **category icons** (about 50 px) plus a small text caption (x ≈ 0.003,
  y 0.845) naming the hovered category. Seen for portrait 1: five icons, captions "Propulsion"
  (propeller icon, 19:24:39) and "Emergency orders" (lifebuoy icon, 19:24:46); other icons are an
  upward arrow (second), a pipe/valve symbol (fourth) and a notepad (fifth). Seen for portrait 2:
  four icons, caption "Search pattern" (19:24:51). Portrait 3 (19:24:53): four icons, no caption
  (chart/course, crosshair, pencil/line, a stacked device).
- Clicking a category opens a centred pop-up row of large **icon-only buttons** (about 110 px
  squares, centred x ≈ 0.5, y 0.73–0.81) with the hovered one outlined orange. Counts seen: 6 icons
  (19:24:41), 5 (19:24:43), 2 (19:24:44), 3 (19:24:51). The fifth (notepad) category instead opens
  a status panel (see Gauges pop-up below). This confirms the manual's "left-click opens his
  primary orders level" and shows the menu has **three levels** (officer, category, order).
- Orders issued via this menu produce log lines (e.g. `CE: Ahead flank`, `CE: New course 087
  degrees!`, `CE: New depth 9 meters!`, `CE: Periscope depth`).

### Message log (x 0.29–0.67, y 0.865–0.97)
- **Three lines** visible at once, line pitch about 42 px (y ≈ 1259, 1301, 1342), large (about 30 px)
  condensed sans text; looks slightly soft/blurry, as if a pre-rendered bitmap font scaled up
  (our note).
- Format `HH:MM  ROLE:  text` (e.g. `13:47  CE:  Ahead flank`, `13:47  WE:  Firing tube 3, sir!`,
  `13:47  SO:  Sound contact, sir! ...`). Role codes seen: **CE**, **WE**, **SO**.
- The **newest line is orange**, older lines are white (19:24:37 to 19:25:34). A long report wraps
  onto the next line and fills two lines (19:25:21).
- A thin **scroll bar** at x ≈ 0.285 (y 0.865–0.99): up arrow at the top, a down arrow at the bottom, and
  an orange thumb (seen at the bottom position in later shots = scrolled to newest).
- Reports seen: speed/course/depth orders echoed by the chief engineer, a torpedo launch report
  from the weapon officer, and a sonar contact (bearing, "long range", movement class).

### Silhouette indicator (x 0.545–0.67, y 0.83–0.86)
A flat green side-view submarine silhouette above the right end of the log, in every shot, always
solid green. (our note) Probably the stealth meter, green meaning low detectability, and consistent
with the manual (green = fairly safe); it never changed colour in these shots and no numeric value
is shown.
- Observed by an agent playing the original stock game (2026-12-12, `orders`): about 30 s
  after ahead flank, with destroyers near, it turned from green to orange, then red; it was
  red-brown while a merchant was firing on the boat (`navmap` `c2`). The observer's shots of
  2026-12-13 show it green at 17 kt flank with nothing near. (our note) So it warns of being
  detected by an enemy in reach, not of the boat's own noise; the layout names its levels by
  minutes to detection (`3 min - highest` .. `1000 min - lowest`, data).

### Quick controls (x 0.68–0.95, y 0.845–0.985)
Three round brass-rimmed dials, each about 185 px across, centres at x ≈ 0.727 / 0.826 / 0.926
(1395, 1585, 1778 px), y ≈ 0.91; under each a **round green button** at its lower left (x ≈ 0.69,
0.79, 0.89; y 0.98) and a **numeric readout** with a unit (monospaced font, orange when the value
is changing, white/grey when steady):

| Dial | Instrument shown | Readout under it | Seen values |
|------|------------------|------------------|-------------|
| Speed | Engine telegraph: cream face with segments labelled in German-language words and red text on the right half (ahead side); black pointer | `N Kts` | 0 (19:24:26), 5, 7, 9 (19:24:43 on), 8 (19:24:53), 5, 4, 6 |
| Direction | Compass card with letters N E S W and degree ring, dark central boss; the card rotates with heading | `N Port` | 0, 20, 36, 40 (several shots), 18, 8, 5, 0 |
| Depth | Fine depth meter, scale 0–25 with the legend "Tiefenmesser" and "m. Wasser"; black pointer | `N m` | 4 (to 19:24:51), 5 (19:24:53 to 19:25:10), 6, 7, 8 (19:25:15 to 19:25:21), 9 |

- Each green button corresponds to the manual's "button in the lower left corner that switches the
  section between two instruments"; no shot shows the alternative instrument (knotmeter, rudder
  indicator, gross depth meter), so the switching is **not observed** here.
- The direction readout counts up to 40 and back to 0 while "New course 087 degrees!" is executed
  (our note: a rudder-angle value with side, since it eases back to 0 with the turn; the compass
  card itself rotates). The word shown was always "Port".
- The telegraph pointer in the dial matches the 3D-room telegraph (in the command room) and the
  last order (pointer at the upper left for "Ahead flank").
- The depth pointer tracks the readout (4 m low on the scale, 9 m at about the 9 mark); the fine
  scale legend and markings (green/red depth bands, snorkel marks) are too small to read.

### Time panel (x 0.955–1.00, y 0.83–1.00)
A small metallic-grey panel at the far right edge: a **+** button (top, y 0.84), a tiny readout slot
(a faint green digit at the edge, probably the compression factor, too small to read), a **−**
button (y 0.89), a **P** button (y 0.95, our note: pause), and a digital **clock** `13:47`
(y 0.975; reads `13:48` from 19:25:26). The manual left the clock's look open: it is a small
digital 24-hour `HH:MM` readout in the bottom-right corner. In real time the clock advanced one
minute over the minute between 19:24:26 and 19:25:26, so compression was presumably ×1 (our
note).

## Pop-ups and overlays seen on top of the HUD
- **Tooltips:** bordered caption box next to the cursor ("Command room", "Telegraph", "Torpedo
  fire control"), bright text on dark.
- **Gauges pop-up (19:24:47)**, from the notepad category of the chief engineer's menu: a framed
  panel (x 0.24–0.74, y 0.56–0.81) with four items on a dark grainy background: a vertical 0–25–50–75–100
  bar with an orange marker at 100 (unlabelled), a **"Battery Amp.m."** half-dial (red/yellow/green
  arc, pointer to the right), a **"Druckluft Kgpr.Cm2"** dial (0–200 with a red band at the top, pointer
  at about 200) and a **"CO2"** half-dial (red band on the right, pointer at the left end). (our note: battery,
  compressed-air and air-quality status.)
- **Event camera inset (19:25:10, 19:25:15, 19:25:21, 19:25:24):** a picture-in-picture box about
  425×275 px at x 0.00–0.22, y 0.63–0.82, bordered in light grey, with a small close box (an X in a
  small frame) in its upper right corner. It showed the launched torpedo / boat from outside (a
  third-person camera). This confirms the "event camera inset at the lower left" in `notes/manual/controls.md`. It
  overlaps the left officers area and the lower left of the main view.
- **Launched torpedo icon (19:25:15):** a small torpedo picture at the top left, x 0.06–0.17, y 0.01–0.025
  (see stations.md).
- **Keyboard help overlay (19:24:56):** see stations.md.

## Scaling behaviour at 1920×1440
- The game fills the whole 1920×1440 frame, **no letterbox or pillarbox**; the 3D view is the
  full frame (the bottom strip overlays its lower 17 %), screens with a paper background fill the
  frame too.
- HUD elements are **anchored to edges**: officers bottom-left, quick controls bottom-right,
  time panel at the right edge, log centred-left, stations panel at the left edge. Nothing floats
  relative to the centre except pop-up order icons.
- Element sizes look like a layout designed for a smaller 4:3 resolution and **scaled up**: round
  dials are about 185 px, portrait tiles 78×105, text glyphs soft-edged. Icons keep sharp pixel
  edges, so it is probably a mix of scaled bitmaps and native-sized geometry (our note). The scaling mode
  at other resolutions is not observable from these shots.
- Reference: dials centred at 0.727/0.826/0.926 of the width, strip top at 0.83 of the height.

## Comparison with the manual
| Item | Result |
|------|--------|
| Quick Controls: three sections speed/direction/depth, button lower left, bottom right | **Confirms**; readouts with units are **new** |
| Compass at top of direction section | Differs slightly: the compass is the main dial here; readout `Port` shown beneath |
| Messages log: time, function, report text | **Confirms**; three-line window, orange newest, scroll bar are **new** |
| Stations panel: 11 icons top to bottom, upper-left | **Confirms**, auto-collapsing strip is **new** |
| Officers panel: six, lower left, left-click selects, highlights messages | **Confirms** order/placement; highlight is a gold frame; category/order menu **new** |
| Stealth meter: single icon, green/red | **Probably confirms** (green silhouette); unconfirmed |
| Clock | **New:** digital HH:MM at bottom right |
| Time compression x1–x1024 | Only +/− buttons and a tiny readout seen; steps not observed |
| Event camera inset lower left | **Confirms** (`notes/manual/controls.md`) |

## Install-state signs
No version number, mod branding or third-party overlay (frame counter, capture tool) is visible
on any screen. The HUD is the stock layout; text is English with some German instrument labels
inside gauge art. A watchmaker's brand name appears on the chronometer dial (part of the art).

## Cross-check with the layout data (2026-12-12, our note)
Rendering `Page layout` from the stock data with OpenSH reproduces the observed HUD: the
officer category and order counts above match once the layout's transparent (unused)
entries are left out; the gauges pop-up shows fuel column, battery, compressed air and CO2
as observed. The green buttons under the dials are the layout's `Toggle Throttle Speed`,
`Toggle Rudder Heading` and `Toggle Depth25 Depth250`: the alternatives are a speed dial
(0–20 knots), a rudder dial (35 each side, `Bb`/`Stb`) and a 0–260 m depth gauge (from the
data; not yet seen in the running original). The collapsed stations panel matches the
layout's `Group shortcuts` `HorizSlide=-30` (a 30 px push to the left leaves the observed
sliver); hovering it slides it in, as observed. Data findings: `notes/formats/menu-ini/README.md`
("Slide-out panels").

## The observer's description of the strip (2026-12-15)
Status: Likely (the observer's account; the stealth meter corrected the same day).
- Stealth meter: one silhouette that changes colour, as in the shots above (the observer's
  first "five stacked lights" was a misreading of the entry names). In stock's page layout
  the five entries share one position (`Pos=7,-3,128,19`) and one picture
  (`data/menu/gui/layout/dialsfdb.tga`) and differ only in tint, from `Color=0x96FA1464`
  (green) for `1000 min - lowest` through `0xC8DC1464`, yellow and orange, to red for
  `3 min - highest`; one shows at a time, updated about twice a second. It goes towards red
  as enemies close in and learn better where the boat is; with nobody near it stays green.
  The "No noise meter" realism option hides it. OAE uses the place for a weather picture
  (`Fog_None`, `Fog_Light`, `Fog_Medium`, `Fog_Medium_High_Winds`, `Fog_Heavy`, tooltip
  "Visibility Report."); GWX puts text readouts there.
- Silent-running badge on the left of that bar, lit while rigged for silent running.
- Each dial has two needles: solid for the boat's present value, pale for the ordered one.
  Readouts: knots, rudder degrees with Port/Stb, metres, local time. Time compression shows
  green at 1× and red when sped up.
- Two depth dials swapped by the small button: `[Dial23]` the shallow one (`RealVal=0,25`,
  for periscope work), `[Dial24]` the deep one (`RealVal=0,260`).
- Surfaced against submerged: the Chief Engineer's second icon is always "Maneuvers" in
  stock (corrected the same day): "Dive modes" sits at the same `Pos=27,-1,26,26` with
  `Color=0xFFFFFF00`, fully transparent, and no order panel behind it, a leftover; nothing
  shows it in either state. The snorkel orders only make sense at the right depth; nothing
  greys out by itself. Three invisible buttons labelled "None" under the helmsman's orders
  do nothing (leftovers).

## The help page (F1) (the observer, 2026-12-15)
Status: Likely; keys behind the page not tested.
- It always opens on the first section (Navigation), whatever the station, and does not
  remember the last one. A column of section buttons beside a large text panel; a button
  swaps the text. F1 again or Close shuts it.
- Sections start with a `#` line in `data/Menu/en_help.txt`; at most eight are shown:
  stock 4 (all), OAE 8 (all), GWX 9 (the first 8; the ninth never appears). The number on
  the first line sets the column width: 120 stock, 210 OAE, 250 GWX.
- The game does not pause behind it; the boat keeps going, and the speed, time-compression
  and station keys probably keep working (the page itself takes no keys).
- A TAB in a help line puts the next character at a fixed column from the start of the line,
  the first line's number (120 / 210 / 250), not an advance by that amount: two or three
  TABs in a row land on the same column, as wide as one; text already wider than the column
  has the next word drawn back at the column, overlapping it (OAE has 58 lines with double
  or triple TABs, lined up as if single).

## Time panel and stations strip (the observer, 2026-12-15)
Status: Likely (the observer's account).
- The small readout is the time-compression factor as a whole number after a small "x"
  (1, 8, 32 ...): green while it can still go up, orange once at the top. The P button is
  the `Pause_game` command (`[Cmd3]` of the commands file, `MnID=0x3F010009`, the button's
  id; Backspace too): it toggles pause, and the world stops (ships, clock, the boat) and the
  sound goes quiet; no banner or dimming known. While paused the readout shows 0 in green (stock colours: `X times val green`
  `Color=0x329632FE`, `X times val red` `0xD26400FE`, orange only at the top factor);
  unpausing goes back to 1x, not to the factor before the pause.
- The stations strip opens only while the mouse is over it (no click or key) and slides
  back at once when the pointer leaves, in a fraction of a second. How far it tucks away:
  `HorizSlide=-30` stock, `-54` OAE, `-24` GWX (the page layout's "Group shortcuts").

## Open questions
- Whether the alternative instruments (above, from the data) look the same in the running
  original.
- Whether the HUD re-lays out or just scales at other resolutions.
- Full set of order icons per officer and their names (only some captions seen).
