# Museum (in-game 3D unit viewer), observed

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/museum-ingame-asset-viewer/` (local only, not in git). |

Eight screenshots, referenced by timestamp (19-22-53 ... 19-23-20). Compared with
`notes/manual/game-modes-and-menus.md` (Museum, p. 11).

## Screen layout (all shots)
- Full screen 1920×1440 (4:3). Black frame about 15-20 px thick around a **3D viewport**
  (about x 22-1898, y 15-878, i.e. the top ~61 % of the screen).
- Below it, a brown/olive paper-like panel with faint curved lines, holding **five columns**
  left to right: **Nationality**, **Category**, **Class**, **Versions (Year)**, **Info**. Each
  list column has an orange up arrow (top right of the column) and an orange down arrow
  (bottom right). The Nationality column has a striped (vertical lines) background and sits in
  a darker inset; the other columns are plain.
- Bottom-left: a boxed **back arrow** button.
- Bottom-right of the Info column: a small white/black diagonal square (corner glyph), shown
  on all shots except the first (19-22-53). Its meaning is unknown (our note: possibly a
  "more text / next page" or resize handle).
- Column headings in a light condensed font; list entries in a spaced-out typewriter-like
  font. **Selected entry = orange text**, unselected = pale cream/white. Info text is orange.
- A custom paper-style arrow cursor (cream, pointed) is drawn over everything.

## Controls / buttons (what is visible)
- Click an entry in each column to select it; the selection cascades left to right
  (Nationality -> Category -> Class -> Version/Year -> Info + 3D model).
- Up/down arrows scroll the lists (Nationality list shows 10 rows at a time; scrolled
  in 19-23-20 so it starts at France and ends at Norway).
- Back arrow bottom-left (presumably leaves the museum; no screenshot of it being used).
- No on-screen camera controls or hints are visible. Camera control scheme is not shown
  (see Camera).

## Categories and units seen
Category column (by nationality):
- American, British: **Warships, Merchants, Aircraft** (19-22-53, 19-23-12).
- German: **Warships, Merchants, U-Boats, Aircraft** (19-22-55 onward, U-Boats selected).
- Norway: only **Warships, Merchants** (19-23-20).

Nationality list entries seen (in order): American, Australian, Brasil, British, Canadian,
France, FreeFrench, German, Greece, India, Italian, Japan, Netherland, NewZealand, Norway
(list continues beyond Norway; the last scroll position was not shown).

Class lists seen:
- American / Warships (19-22-53): Bogue Escort Carrier (selected), Casablanca Escort Carrier,
  Clemson Destroyer, Fletcher Destroyer, Somers Destroyer, Buckley Destroyer Escort, Evarts
  Destroyer Escort, JC Butler Destroyer Escort, Armed Trawler, Elco Torpedo Boat.
- German / U-Boats (19-22-55 ...): Type IIA, IID, IXB, IXC, IXD2, VIIB, VIIC, XXI Submarine.
  (VIIC selected in later shots; IIA in the first.) No VIIC/41, IXC/40 or VIID are listed
  separately (our note: variants may be handled by the Year column).
- British / Warships (19-23-12): King George V Battleship (selected), Nelson Battleship,
  Revenge Battleship, Illustrious Fleet Carrier, Bogue Escort Carrier, Dido Light Cruiser,
  Fiji Light Cruiser, Auxiliary Cruiser, C Class Destroyer, Clemson Destroyer (list scrolls
  further; the British list evidently includes lend-lease classes).
- Norway / Warships (19-23-20): Flower Corvette (selected), Armed Trawler.

Year column (Versions): the years offered depend on the class: 1942-1945 for the Bogue
class, 1939-1945 for the Type IIA, 1940-1945 for the VIIC and the KGV, 1940-1945 for the
Flower. (our note: the year selects a refit/armament version, as the manual says.) Selecting
a year changes the model and/or text: in 19-23-08 year 1945 is highlighted for the VIIC and
the model shows a different bridge with a twin flak platform (two-tier "wintergarten"-type
bridge rear) versus the earlier shots. Info text stayed identical between 1940 and 1945 for
the VIIC (same numbers), so the year changed the model only (as far as visible).

## Info fields (exact labels, orange text)
Warships:
- Displacement, Length, Beam, Draft, Mast, Speed (knots).
- Main Battery, Secondary Battery (when present), Anti-Aircraft Battery, ASW (label present,
  value cut off or blank in 19-23-20 because the Info area ends at the bottom edge; the
  Anti-Aircraft / ASW lines are clipped by the panel, so the text area probably scrolls or
  is simply truncated).
- Values seen: Bogue Escort Carrier: 14,055 t; 152 m; 26 m; 8.2 m; mast 33.8 m; 18 knots;
  main 2 x 5"; AA 8 x twin 40mm Bofors and 20 x 20mm Oerlikon. King George V: 35,900 t; 244 m;
  36 m; 8.5 m; mast 54.8 m; 27 knots; main 10 x 14"; secondary 16 x 5.25"; AA list clipped.
  Flower Corvette: 950 t; 60.6 m; 9.7 m; 3.5 m; mast 20.9 m; 16 knots; main 1 x 4"; AA 1 x quad
  2pdr pompoms; ASW label with no visible value.
Submarines:
- Displacement (surfaced), Displacement (submerged), Maximum speed (surfaced), Maximum speed
  (submerged), Range surfaced at 12 knots, Range submerged at 4 knots, Diving depth. Units:
  tons, knots, nm, m.
- Type IIA: 254 / 303 tons; 13 / 6.9 knots; 1,050 nm / 35 nm; diving depth 100 m.
  Type VIIC: 761 / 865 tons; 17 / 7.6 knots; 6,500 nm / 80 nm; 150 m.
- No armament line is shown for the submarines (no torpedo/gun counts), no crew count, no
  year-specific figures.
Aircraft and merchants were not displayed in these shots; their fields are unknown.
No descriptive prose is shown; Info is purely a short stat block.

## 3D view and camera behaviour
- The model is shown from an **orbiting external camera** at roughly the model's height or
  slightly above/below, a few ship lengths away. Between shots the camera angle changes (side
  view, near head-on / stern-on from above, three-quarter views), so the user can orbit and
  (apparently) zoom. Ships fit the viewport with margin; the camera distance adapts to unit
  size: the destroyer-sized Flower corvette is much closer than the battleship.
- Cursor is visible over the viewport in several shots (19-23-03 onward), so orbiting is
  probably done with the mouse (our note: not confirmed which button).
- Ships appear to move: wake/bow spray and stern wash are shown (19-22-53, 19-23-12,
  19-23-20) and the sea surface animates, so the model is shown underway (our note: the
  camera may be following; with the heading changing between shots the model or camera
  rotates).
- Aircraft: not observed (the manual example shows an aircraft over water).

## Background and lighting
- **Surface units**: real-time ocean scene, same sea as in the patrol game. Horizon at about
  40 % height in 19-23-12 and 19-23-20, overcast pale grey-blue sky with soft cloud mottling
  and a hazy horizon; dark teal-grey sea with small choppy wavelets and subtle light
  highlights. In 19-22-53 the camera is high and looking down, so no sky or horizon is
  visible, only sea with long-period swell plus chop and a white wake.
- Light is diffuse (overcast), no hard cast shadows visible on the ships; ships have mild
  baked-looking shading. Dazzle camouflage patterns (blue-grey, grey, green) on the Bogue,
  King George V and Flower; rust streaks on the Flower hull.
- Smoke: thin dark smoke puffs from the funnels of the KGV and the corvette (small sprite
  particles, see 19-23-12 and 19-23-20). The corvette's flag (Norwegian) is rendered at the
  masthead with a textured flag. Small crew figures are visible on the corvette deck and the
  Bogue.
- **Submarines (U-Boats)**: viewed **underwater**: the viewport is a smooth vertical gradient
  of blue (lighter blue-grey near the top, darker navy at the bottom), with faint diagonal
  light-ray streaks from the surface at the top (19-22-55, 19-23-08), a few rising bubbles
  and tiny particles around the conning tower. Hull has a mottled caustic-like light pattern
  projected on it. Distant parts of the hull fade into the blue (depth fog). Looking
  head-on (19-23-01) the boat is small and strongly fogged. The surface is only visible as
  light streaks in the top-left of 19-23-08, so the camera is below the waterline.
  (our note: both settings use the in-game water volume rather than a separate studio scene.)

## Comparison with the manual
- **Confirms**: five columns Nationality / Category / Class / Versions (Year) / Info, back
  arrow bottom-left, up/down scroll arrows, ~60 % 3D view, nationality list order and
  entries (German, Greece, India, ... Norway), Category values Warships/Merchants/Aircraft,
  Years such as 1939-1945.
- **Differs / adds**: the manual's category list has three entries; the game also has
  **U-Boats** for German. Info is not empty: a stat block per unit (fields above). The manual
  does not state that submarines are shown underwater while surface ships are shown at sea.
  Manual example shows an aircraft; none observed here.
- **New**: selected = orange text; the exact info field names; the year selection changes
  the displayed model; shown classes (carriers, destroyer escorts, Flower corvette, armed
  trawler, Elco torpedo boat, battleships).

## Install state
- No version number, mod branding or overlay is visible in these screenshots. Entries such as
  Elco Torpedo Boat, Free French, Brasil spelling are as in the game data and not clearly
  mod additions (our note: cannot tell whether stock or expanded unit lists).

## Open questions
- Camera control scheme (orbit/zoom buttons, speed, limits, auto-rotate?).
- What the corner glyph in the Info panel does; whether Info scrolls.
- Aircraft and Merchants stat fields; whether a model is shown for aircraft in flight.
- Whether the year changes only visual model details or also stats for other classes
  (here: only model, stats identical for VIIC 1940 vs 1945).
- Remaining nationalities after Norway and whether Italian/Japan/etc. have U-Boat-like
  categories.
- Whether the ship wake is an animated model movement or a camera trick.

## OpenSH's museum blurred (the observer, 2026-12-18)
- **What was seen** (OpenSH, OAE, a very wide window, TAA on, motion blur off; the observer's
  screenshot, not kept in the repo): the museum's 3D view of a fleet tanker was soft all over,
  hull, masts, horizon and clouds alike, as if blurred by several pixels; the page's text was
  sharp. Patrols had been played earlier in the same session.
- **Cause** (our note, from the code, reproduced headless): the periscope's scene blur
  (`Renderer::set_scene_blur`, 4 px at 768 lines when the boat is above the set's blur speed,
  2 px while the scope travels) is set by the game's view every frame and nothing cleared it
  when the game was left or paused under the menu, so the museum's scene was drawn through it.
  With that blur left on the renderer the museum's stills (OAE, TAA) have a gradient energy of
  5.0 / 4.4 / 6.1 at 1920×1080 / 2560×1080 / 2000×700 against 52.2 / 42.4 / 48.3 once the
  museum clears it (`tools/local/game/look/museumblur/`, local only). The museum now clears
  every per-view state a game leaves (`documentation/game/front-end.md`, "Museum").
- **Not the cause**: the render size (the museum draws at the output's own pixels, render
  scale 100 %), the view's area (the 3D view and the bottom panel keep the frame's border
  between them, about 20 px at that size, as in the headless stills of every set; the black
  at the right of the screenshot lies outside the page). TAA itself softens the moving museum against MSAA
  (OAE 1920×1080, the camera turning: gradient energy about 41-61 with TAA by frame rate
  30-480 fps, 108 with 4× MSAA): the usual temporal softness, not this report.
