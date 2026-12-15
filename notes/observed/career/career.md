# Career: from the main menu to the start of the first patrol (observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | Observed by an agent playing the original stock game (2026-12-12): stock data, default realism (29 %), 1024×768, a new profile folder with no earlier careers. 25 screenshots `c01`–`c25` (local only, outside the repository). The Naval Academy path is not covered. |

Compared with `career-menus.md` (the user's screenshots of 2026-12-11) and with OpenSH's
career screens (`documentation/ui/screens.md`, "Screens and the front end").

## The way in
| Shot | Screen | Seen |
|------|--------|------|
| c01 | Main menu | The entries; top left the profile line "Lieutenant Jr.: Player". |
| c02 | PROFILES (after CAREER) | "Profiles list" with one row "Player" (orange, selected) and scroll arrows; "Delete profile"; "Enter new profile" over a name box holding "Player", "Accept" beside it. Porthole background, the motto ticker at the bottom. |
| c03 | after Accept | Title "NEW CAREER"; two entries NEW CAREER and SAVED CAREER (no CONTINUE CAREER with no career saved). |
| c04 | CAREER (new career) | Starting Year 1939 between two orange arrows with the year's text; Flotilla "1st Flotilla" between arrows with its history; on the chart the two 1939 bases with a boat silhouette and a flotilla label each: "1st" at Wilhelmshaven (orange: the chosen flotilla), "7th" at Kiel; back arrow and Start. |
| c05 | the year's right arrow | 1940: a new year text; the bases on the chart change to Brest (1st, orange), Lorient (2nd) and St. Nazaire (7th). |
| c06 | the flotilla's right arrow (1939) | 7th Flotilla, based at Kiel. |
| c07 | both left arrows | back to 1939, 1st Flotilla. |
| c08–c10 | CAREER MENU (the office) after Start | The office from above; calendar "1939 / 1 / September / Friday"; bottom left the captain's panel: Captain Player, PLAYER'S RANK Lieutenant Jr., RENOWN 500.00, UBOAT IIA, FLOTILLA 1st Flotilla. The office appeared within about 60 s of Start. |

## The office's objects
The name shows in a small box beside the cursor when it is over an object (c09: "UBOAT"
over the small desk).

| Object | Label | Opens |
|--------|-------|-------|
| filing cabinets (top left) | CREW | BARRACKS (c13) |
| radio (left) | OPTIONS | OPTIONS: Sound settings, Video settings (c15); its back arrow sits higher than elsewhere |
| wall map (top) | MISSION | CAMPAIGN: the patrol orders (c20) |
| desk (middle) | LOGS | LOGS: the desk close up (c14) |
| small desk and chair (front) | UBOAT | UBOAT (c11) |
| door (top right) | RETURN TO MENU | the main menu (the calendar beside it showed the same label) |

- UBOAT (c11): the boat's designation and type (Type IIA), the boat's picture, the tabs U-Boats, Conning Towers,
  Weapons, Torpedoes, Equipment, Specials; the type's data sheet (displacement, top speeds,
  ranges, dive depth 100 m, dive time); "Renown 0" for the item shown. Back returns to the
  office (c12). As in `career-menus.md`. Details (observed by an agent playing the original
  stock game, 2026-12-12, read from c11): top left an info box "Captain / Player, PLAYER'S RANK /
  Lieutenant Jr., RENOWN / 500.00" (labels cream, values orange) with the date "September 1,
  1939" under it; beside the title "UBOAT" the line "U-2 TypeIIA"; the boat picture carries its
  conning tower and gun; the left list holds only "IIA"; the item header a small boat picture and
  "TypeIIA"; the data sheet is the boat's menu text (strings from 850: "Displacement (surfaced): 254
  tons" .. "Dive time: 35 sec"); no Confirm button and no close box.
- BARRACKS (c13): the boat's designation and type (Type IIA), officers 4/4, petty officers 6/9, sailors 13/14; the
  compartments with their men; crewmen in base to enlist: three Lieutenant Jr. officers of
  renown value 400 each; current renown 500.00. As in `career-menus.md`. Details (same
  provenance, read from c13): the sepia photo-collage backdrop; the header "U-2 TypeIIA" top left
  with OFFICERS, PETTYOFFICERS, SAILORS each above a green bar (the rest dark grey) and
  "4/4", "6/9", "13/14" right of the bars; no damage-control team box, no hull integrity, no item
  squares over the cutaway; leader seats of the working rooms empty, petty officers drawn as
  brown figures with badges among the sailors; the CREWMAN IN BASE list shows three rows (face,
  rank board, name over rank, qualification icons, value) with a scroll bar, and the detail panel
  at the right is empty while nobody is chosen; Enlist and Dismiss greyed.
- LOGS (c14): the desk with papers, a telephone and a model boat; over the telephone the
  label "TRANSFER". (Our note: the layout's `Page logs` has the hotspots Transfer,
  PersonalFiles, UboatAcces, Awards, Career and Patrol.)

## The patrol orders and the start
- CAMPAIGN (c20): "Submarine Type: IIA / Departure Point: Long 8° 09' E, Lat 53° 33' N,
  heading 66° / Grid (Patrol Area) AN16 / Starting Base: Wilhelmshaven / Return To Base:
  Wilhelmshaven"; bottom "Realism 29%", "Change Realism", "Start". (The agent's own
  summary listed the grid as AN81 and the latitude as 53° 53'; the screenshot shows AN16
  and 53° 33', which agree with the data: the departure point of `Flotilla.cfg` and a grid
  of the month's pool.)
- DIFFICULTY SETTINGS (c21, Change Realism): EASY, NORMAL, HARD, REALISTIC; ticked by
  default Limited batteries, Limited O2, Realistic repair time, Realistic sensors, Dud
  torpedoes; REALISM 29 %; ACCEPT. Esc (c22) returns to the orders unchanged.
- Start (c23): the command room just after loading, still dark; 0 kn, 4 m, the clock
  **11:34**. The patrol was loaded about 14 s after Start.
- External view (c24): **the patrol starts in harbour**: the boat lies stopped alongside a
  quay in Wilhelmshaven, brick sheds and cranes behind it, people standing on the quay.
- Navigation map (c25): the German Bight; the boat at the Wilhelmshaven marker, Hamburg to
  the east; squares AN95–AN98 labelled around it.

## The chart's markers and the hotspot tooltips (measured on the shots)
Pixel positions on the 1024×768 shots (measured 2026-12-15).
- Base circles (white rings, about 18 px): c04/c06 (1939) Kiel centre about (919, 348),
  Wilhelmshaven (882, 367); c05 (1940) Brest (602, 564.5), Lorient (644.5, 604.5),
  St. Nazaire (669.3, 633.8). The chosen flotilla's circle, base name and flotilla label are
  orange; the others white.
- Each base name sits right of its circle (its box's left edge about 11 px from the circle's
  centre), on a dark grey box a few pixels wider than the name, vertically centred on the
  circle. Each flotilla's label ("1st", "7th") sits left of the circle with the boat
  silhouette further left; where two bases lie close the rows are shifted apart (Kiel's row
  up above Wilhelmshaven's; St. Nazaire's row down below Lorient's).
- (Our note) Fitting an equirectangular chart to the five circles against the flotillas'
  departure points in `Flotilla.cfg`: x = 709.1 + 20.98·lon, y = 2504.0 − 39.80·lat, residuals
  up to 14 px (Brest), about 8 px RMS across and 9 px down. The chart art's own graticule
  labels do not agree with the markers in x.
- Tooltip (c14, the telephone): "TRANSFER" in light grey (about 165) on a black box with a
  1 px grey frame (about 156), 63 × 21 px. The user's 19-23-45 screenshot (`career-menus.md`)
  shows "MISSION" in the same box, its top-left corner about 22 px right of and 7 px below the
  pointer's tip (in 1024 units), about 53 × 21 px.

## What follows for OpenSH (our note)
- **The first patrol's grid is drawn.** Two new 1939 careers of the 1st Flotilla got AN47
  (2026-12-11) and AN16 (here): the first and the last of the five grids of the September
  pool's first row (`notes/content/rules/flotillas.md`). The pool's other rows lie farther
  out (AM, AL, BF, BE squares). OpenSH draws the first patrol among the first row.
- **Start of patrol in harbour, at the base**: the departure point of `Flotilla.cfg` is
  only where the orders say the patrol leaves (it lies in the approaches, about 8.6 km from
  the town's naval base unit of the campaign's land layer). OpenSH starts the boat at that
  naval base unit (`Type` 407, the base's name), with its heading.
- **Time of departure varies**: the first patrol of 1 September 1939 started at about 13:46
  on 2026-12-11 (`career-menus.md`, `../ui/hud.md`) and at about 11:34 here. The observer
  (2026-12-12, from play): the game sets the date, then rolls a random hour and minute;
  departures at any time of day or night (03:00 in the dark is common), no other rule.
  OpenSH rolls it from the career seed.
- The flow is CAREER → PROFILES → NEW CAREER → set-up → the office → MISSION → orders →
  Start; the office comes before the orders.

## Open questions
- How the departure time is chosen; whether later patrols draw from other rows (by date,
  boat range or patrol number).
- The chart's projection of the packs' set-up pages (not observed; fitted to their art).
- What CONTINUE CAREER looks like once a career exists.
