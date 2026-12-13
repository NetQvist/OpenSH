# Career set-up and base screens (observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/career-menu/` (14 images), local only, not in git. |

Compared with `notes/manual/career.md`. Timestamps are file names (`19-23-41` = 19:23:41).
Positions are fractions of 1920×1440.

## Career setup, `19-23-41`
- Full-screen sepia naval grid chart (a German-language chart of the North Sea and British Isles
  with a "for official use only" legend at the top and lettered grid squares such as "AN", "BF",
  "BG") under translucent brownish panels.
- Top-left: title "CAREER" (x ~0.12, y ~0.03); below it the rank and profile name line
  ("Lieutenant Jr." + name) over a ghosted eagle emblem.
- Left column (x 0.07-0.41):
  - "Starting Year" heading (y ~0.20); selector bar (orange left arrow, value box, orange right
    arrow, y ~0.25) showing 1939.
  - A text frame (y ~0.30-0.48) with a short strategic summary of the year (summarised: Europe
    about to go to war again, the navy not fully prepared, the main target British commerce
    shipping, the tonnage war starting).
  - "Flotilla" heading (y ~0.51); selector bar showing "1st Flotilla".
  - A text frame (y ~0.61-0.86) with the flotilla's history (summarised: founded September 1935
    under the officer who later led the U-boat arm; base Wilhelmshaven at the war's start; moved
    to a French Atlantic port in August 1940; disbanded September 1944; first the small coastal
    Type II boats, later the larger Type VII).
  - Bottom: back button (x ~0.09-0.12, y ~0.9) and a "Start" button (x ~0.32-0.39, y ~0.89-0.94)
    with a small red boat icon.
- Right: the chart shows two flotilla markers (boat silhouettes with labels): "7th" next to Kiel
  and "1st" next to Wilhelmshaven (orange = the selected flotilla's base), each base with a small
  circle icon and a name label.
- A large pencil lies across the chart from the top centre (decoration).

Comparison: **confirms** nearly all of the manual's screenshot (title, year selector with arrows,
year text, flotilla selector, flotilla history, back and confirm buttons, grid chart with bases).
**Details added**: the confirm button is labelled "Start"; for 1939 only two base markers (1st at
Wilhelmshaven, 7th at Kiel) are drawn, matching the manual's table (1939: only 1st and 7th); the
defaults shown are 1939 and 1st Flotilla (the first entries); a Type IIA start matches the table
(1st/1939 = IIA).

## Career menu (office), `19-23-43`, `19-23-45`
- Top-down view of a dim sepia office (a wall map with grid, filing cabinets, radio equipment, a
  large desk with papers and a telephone, a smaller desk with a typewriter and gramophone, stools,
  wall posters with German slogans at the right). Orange title "CAREER MENU" top right.
- Wall calendar top right (x ~0.82-0.97, y ~0.11-0.43): "1939", big day number "1", "September",
  "Friday" (game date 1 September 1939).
- Info panel bottom left (x ~0.06-0.27, y ~0.66-0.99), label/value pairs: Captain (profile name),
  PLAYER'S RANK Lieutenant Jr., RENOWN 500.00, UBOAT IIA, FLOTILLA 1st Flotilla (labels in a white
  typewriter font, values orange).
- Back button bottom-left.
- `19-23-45`: with the pointer over the wall map (x ~0.43, y ~0.14) the ceiling lamp turns
  green-lit and a small tooltip "MISSION" appears beside the cursor, so the wall map opens the
  patrol/mission flow.

Comparison: **confirms** the manual's office scene, calendar and info panel; the manual's
illegible fifth field is "UBOAT" or "FLOTILLA" (five fields in total here: captain, rank, renown,
boat, flotilla). **New**: starting renown is 500.00 for a fresh career; hovering an object
highlights it and shows a tooltip naming the target. Which objects lead to the other screens is
only partly visible (our note: Barracks, U-Boat, Logs, etc. probably map to office objects).

## Barracks, `19-23-50`
- Title "BARRACKS" orange top right with the date "September 1, 1939" below it.
- Background: a pale sepia collage of crew photographs.
- Top-left panel: the boat's designation and type (a Type IIA) with three bars and counts: OFFICERS
  4/4, PETTYOFFICERS 6/9, SAILORS 13/14 (green fill bars). Current total 23 (our note: of a
  maximum 27).
- Centre: a cutaway side view of the boat; above it two station boxes: "flak" (small icon, no men
  shown) and "bridge" (star icon, a green bar, four man icons: a captain portrait plus three men).
- Below the hull, left to right, seven boxes each with a header icon/label and a green capacity
  bar: electric engines; diesel engines; stern quarters; command room (portraits labelled CE, NO,
  WP); sonar radio (slots labelled SONAR and RADIO); bow quarters; bow torpedo. Each box shows man
  silhouettes (empty slots grey/black, filled slots a coloured figure, some with a small
  qualification badge). The first slot of most boxes is a larger dark silhouette (a leader slot,
  our note).
- Bottom left: category buttons "OFFICERS" (orange, selected), "PETTYOFFICERS", "SAILORS", and
  above them "Awards" (small, x ~0.03, y ~0.64).
- Bottom centre: a list titled "CREWMAN IN BASE" with columns NAME & RANK, QUAL, RENOWN VALUE;
  three rows (portrait, name, rank "Lieutenant Jr.", two qualification icons, value 400 each)
  and a scroll bar at the right. The three recruitable men are officers.
- Bottom right: a large empty detail panel (no man selected).
- Bottom row: "CURRENT RENOWN 500.00" at left; greyed-out "Enlist" and "Dismiss" actions at right.

Comparison: **confirms** the category buttons, list of recruitable men, compartment boxes with
slots, renown strip, and back button. **Differs**: the crew complement is shown as bars with
current/max counts instead of the manual's Min/Max/Crt table; there is no stern torpedo room box
(the manual's example boat had one; our note: the Type IIA has bow tubes only); "Awards" is a
button here; there are "Enlist"/"Dismiss" actions. **New**: each recruit has a renown value (400
for these lieutenants).

## Logs, `19-23-51`
- Close-up of the office desk (rotary telephone, a desk model of a submarine, a wooden box with an
  eagle emblem, an ink stand, scattered typed sheets and photos, a mug). Orange title "LOGS" top
  right. Back button.
- The typed sheets contain small German text, illegible at this size; not transcribed.
- No list or buttons are visible; either the log is empty at the start of a career or it is only
  opened by clicking a sheet (our note).

Comparison: **new**; the manual has no Logs screen (it describes Player options with progress and
awards; this may be that function, our note).

## U-boat screen, `19-23-54`
- Blueprint-style brown background with faint technical drawings. Top-left info box: Captain,
  PLAYER'S RANK, RENOWN 500.00, with the date "September 1, 1939" below it.
- Title "UBOAT" orange (x ~0.22, y ~0.02) followed by the boat's designation and type (Type IIA).
- Large side-view picture of the boat across the upper half (x 0.23-0.77, y 0.17-0.37).
- Row of six icon tabs (y ~0.40-0.51) with labels below (y ~0.48): U-Boats, Conning Towers,
  Weapons, Torpedoes, Equipment, Specials. The selected tab is white with a glow; the others are
  orange. Specials has a medal-like badge icon.
- Lower area: at left a category column with scroll arrows (x ~0.20-0.23, y ~0.56 and ~0.87); a
  header bar (x 0.23-0.86, y 0.54-0.62) showing the current item with a small picture and its name
  ("TypeIIA"); below it a data sheet; at right "Renown 0" (cost of the shown item).
- Data sheet for TypeIIA: Displacement surfaced 254 tons; submerged 303 tons; max speed surfaced
  13 knots, submerged 6.9 knots; range surfaced at 12 knots 1,050 nm; range submerged at 4 knots
  35 nm; diving depth 100 m; dive time 35 sec.
- Bottom: back button; a "?" help button at the bottom right (x ~0.93-0.96, y ~0.93-0.98); a small
  white resize/corner triangle at the data panel's lower right.

Comparison: **confirms** the manual's U-boat options screen (info block, boat header, side view,
tabs, three areas, data sheet). **Differs**: the sixth tab is labelled "Specials" (manual: label
illegible, presumed emblems); the manual's data-sheet example was a weapon, here a boat.

### Tab contents seen
- U-Boats (`19-23-54`): category list entry "IIA" only (our note: only the current type is
  available at this date); the sheet above.
- Weapons (`19-23-55`): category list "Light Flak" only; the central list and data sheet are empty
  (no Deck Gun category: the IIA has no deck gun).
- Conning Towers (`19-23-56`): category "IIA/1"; item "IIA/1" with a small tower picture and a
  sheet "Weapon Emplacements": Deck Gun: none; Heavy Flak: none; Light Flak: 1 emplacement;
  Renown 0.
- Specials (`19-23-57`): empty category list and empty main list; the badge icon is highlighted
  under the pointer.
- Equipment (`19-23-57_2`): categories "Batteries" and "Hydrophones"; two circular markers with
  leader lines point to positions on the boat (a battery icon mid-ship, a hydrophone icon near the
  stern); the list is empty in this capture.
- Torpedoes tab: not captured.

Comparison: the manual lists many equipment items (snorkel, radar, sonar, etc.); in September 1939
on the IIA only Batteries and Hydrophones appear (our note: gated by date and type).

## Campaign (patrol start), `19-24-08`
Probably reached via the wall map's "MISSION" hot spot (our note).
- Orange title "CAMPAIGN" top right.
- Left: a large cream paper sheet with a blackletter letterhead of the naval high command, a paper
  clip and a stamp ending in "COMMANDER". Typed data: Submarine Type: IIA; Departure Point: Long
  8° 09' E, Lat 53° 33' N, heading 66°; Grid (Patrol Area) AN47; Starting Base: Wilhelmshaven;
  Return To Base: Wilhelmshaven.
- Bottom left of the sheet: "Realism 29%". Bottom right: "Change Realism" and a "Start" button
  with a boat icon. Back button.
- Right: dark panel with columns of faint blackletter glyphs (decoration) and an officer photo at
  the bottom.

Comparison: **new**: the manual does not describe this page. It shows that a patrol briefing gives
boat type, departure position, heading, patrol grid and bases, and the realism percentage (29 %).

## Difficulty settings, `19-24-11`, `19-24-12`, `19-24-17`
Reached through "Change Realism".
- Orange titles "DIFFICULTY SETTINGS" (top right) and "DIFFICULTY" in a wide frame (top).
- A row of four presets in dark tiles (y ~0.21): EASY, NORMAL, HARD, REALISTIC (the hovered name
  turns orange).
- Two columns of check boxes:
  - Left: Limited batteries; Limited compressed air; Limited O2; Limited fuel; Realistic
    vulnerability; Realistic repair time; Realistic ship sinking time; Manual targeting system; No
    map contact update.
  - Right: Realistic sensors; Dud torpedoes; Realistic reload; No event camera; No external view;
    No stabilize view; No noise meter; No Weapon Officer assistance.

  (17 options in total.)
- An empty framed box (bottom left, x 0.20-0.62, y 0.75-0.92), probably help text on hover (our
  note).
- Right bottom: "REALISM" heading and a value "29 %" in orange, then "ACCEPT" in large letters
  (x ~0.66-0.80, y ~0.89).
- `19-24-11`: ticked are Limited batteries, Limited O2, Realistic repair time, Realistic sensors,
  Dud torpedoes (5 ticks); everything else empty; Realism 29 %.
- `19-24-12` (pointer over REALISTIC, REALISTIC name orange): all 17 boxes ticked, Realism 100 %.
- `19-24-17`: all boxes empty, Realism 0 %, with a small cream paper dialog "Are you sure?" with
  "Yes" (pointer on it) and "No" in the middle of the screen: a confirmation when switching preset
  (probably EASY, our note).
- Realism % looks like a weighted sum of the ticked options (our note: 5 ticks = 29 %, 17 ticks =
  100 %, so options carry different weights).

Comparison: **confirms** that difficulty is a career-level setting (manual: set under "Career
Options"). **New**: a per-option screen with four presets and a realism percentage, reached from
the patrol-start page (the manual's Career Options screen with audio and video was not captured).
The manual's remark that on the "Historical" setting each targeting step is manual (pp. 38, 40)
probably relates to "Manual targeting system" (our note).

## Navigation flow within the career section
| Time | Screen |
|------|--------|
| 19:23:41 | Career setup (1939, 1st Flotilla) |
| 19:23:43 | Career menu (office) |
| 19:23:45 | Office, hover on wall map, tooltip "MISSION" |
| 19:23:50 | Barracks |
| 19:23:51 | Logs |
| 19:23:54-57 | U-Boat screen: tabs U-Boats, Weapons, Conning Towers, Specials, Equipment |
| 19:24:08 | Campaign (patrol start) |
| 19:24:11-17 | Difficulty settings |
| 19:24:20 | Patrol loading screen (`../ui/loading-screens.md`) |

The manual's Player options and Career Options screens were not captured.

## Install state and mod signs
No mod-pack branding, extra flotillas or unusual values seen; the 1939 flotilla markers and the
Type IIA start match the manual's table. Starting renown 500.00 and a recruit value of 400 are
data points for the stock game.

## Open questions
- Which office objects open Barracks, U-Boat, Logs, Player options and Career options?
- Is "Logs" the same as the manual's Player options (progress, awards, transfer)?
- Torpedoes tab content for a IIA in 1939 (not captured).
- Realism weight per option and the exact option sets of the presets NORMAL and HARD (only the
  default 29 % state and the REALISTIC 100 % state were seen; EASY's set is assumed empty).
- Meaning of the larger dark leader slot in each Barracks compartment.
- How do the "flak" and "bridge" station boxes in Barracks relate to the watch crew?
- What does "Specials" offer later in a career (the manual suggests emblems)?
