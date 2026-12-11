# Career mode

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, printed pages 5, 7–11, read 2026-12-11. Paraphrased, not copied. Screenshot descriptions are from the manual's low-resolution grey-scale images; small text in them is partly illegible and marked as such. |

## Core rules
- Career is called the core of the game. It runs on a **dynamic, random campaign engine**
  grounded in the historical situation, so each career is different (p. 7). The same engine
  also populates single missions (see `game-modes-and-menus.md`).
- **Renown** measures performance: after **each patrol** the player earns renown for
  objectives achieved and enemy units destroyed; it **accumulates** over the career (p. 7).
- Renown is spent to get better boat types, better equipment and new crew (p. 7, 9–10).
- If renown becomes **negative**, the career may end abruptly (p. 7). ("May": the exact
  condition is not stated.)
- Graduating all Naval Academy tutorials gives **bonus renown** at career start (p. 5; amount
  not stated).

## Career timeline (p. 7)
- The in-game calendar runs from the moment the career starts; patrol time and time in base
  both add to it.
- Between patrols, time is spent on base activities: repairing a damaged boat, changing boat
  type, upgrading a system.
- **Minimum two weeks of game time** in base between patrols. (Whether the listed actions
  lengthen the stay beyond two weeks is implied but not quantified.)
- The war **always ends in May 1945**, whatever the start date.

## New career setup (p. 7–8)
- Despite random elements, the player chooses a **starting year** and an **initial flotilla**.
  These determine the starting boat type, the theatre of operations and the nature of the
  warfare.
- Start year: any year **1939–1943**. A later start means a **more capable enemy**.
- Flotilla: determines **home base** and **boat type** assigned.

### Flotilla × year → starting boat type (p. 8)
| Flotilla | 1939 | 1940 | 1941 | 1942 | 1943 |
|----------|------|------|------|------|------|
| 1st  | IIA | IID | VIIB | VIIC | – |
| 2nd  | – | VIIB | IXB | IXC | – |
| 7th  | IIA | IID | VIIB | VIIC | IXC |
| 10th | – | – | – | IXB | IXC |
| 11th | – | – | – | VIIC | VIIC/41 |
| 29th | – | – | VIIB | VIIB | VIIC |

"–" means the combination is not listed, i.e. presumably that flotilla cannot be chosen in that
year. Consequences: in 1939 only the 1st and 7th are available; in 1943 the 1st and 2nd are
absent. Note 7th/1943 gives a Type IX boat although the 7th otherwise uses Type II/VII.
Types IIC, VIIC/42?, IXD2 and XXI never appear as a *starting* boat in this table (the boat
list itself is in `uboat-types.md`); they can only be obtained later via U-boat options.
(Exactly which types exist is covered elsewhere; this note only records that the table
lists IIA, IID, VIIB, VIIC, VIIC/41, IXB, IXC.)

### New-career screen (screenshot, p. 7)
- Title "CAREER" top left.
- Left column (dark panel over the map), top to bottom:
  - player rank and name (e.g. "Lieutenant Jr." + surname);
  - **Starting Year** heading; a selector bar with left/right arrow buttons around the year;
  - a text box describing the strategic situation of that year (example mentions long-range
    boats operating off the American coast);
  - **Flotilla** heading; a selector bar with left/right arrows around the flotilla name
    (example: 29th Flotilla);
  - a text box with the flotilla's history (founding date, commander, operating area, bases,
    boat types used);
  - bottom row: back arrow (left) and a confirm button (right; label illegible).
- Right / background: a large naval **grid chart** (lettered large squares such as "AN",
  numbered small squares) of the European waters; small boat silhouettes with labels mark
  flotilla bases (e.g. Bergen, La Spezia readable), so the chart shows the bases on offer.

## In-base Career menu (p. 8–10)
Reached at career start and after **every return from patrol**; it holds the career-only
options.

Screenshot (p. 8), "CAREER MENU" screen:
- Top-down view of a dimly lit **office** (desks, filing cabinet, chairs, door).
- Top right: title "CAREER MENU" and a tear-off **wall calendar** showing the current game date
  (large day number, month and weekday).
- Bottom left: an info panel listing, as label/value pairs, the captain's name, his rank
  (e.g. "Lieutenant Jr."), renown, and the flotilla (one further field illegible).
- Back arrow bottom left.
- The four sub-menus below are presumably reached by clicking objects in the office; the
  manual does not say how (open question).

### U-Boat options (p. 9)
Gives access to:
- newer **U-boat types**;
- upgraded **conning towers**;
- newer **flak guns**;
- the boat's **torpedo loadout** before sailing;
- new or upgraded **systems**: engine upgrades, snorkel, batteries, hydrophones, sonar,
  radar, radar warning, sonar decoys;
- a personalised **boat emblem**.

Costs and rules:
- Changing to a new boat or upgrading the conning tower **costs renown**; getting newer types
  **early** needs **large amounts** of renown (implies price depends on date vs. availability).
- The **basic torpedo load is free**; adding **advanced torpedo types** costs renown.
- Improving or adding systems costs renown.
- The **right to carry an emblem** and to customise it depends **only on patrol performance**
  (not bought with renown).

Screenshot (p. 9):
- Top-left info block: captain name, rank, renown (as on the career menu).
- Header "U-BOAT" with the current boat's designation and type beside it.
- Large side-view model of the boat across the upper half.
- A row of **six tabs** with icons, left to right: **U-Boats**, **Conning Towers**,
  **Weapons** (selected in the screenshot), **Torpedoes**, **Equipment**, and a sixth tab with
  a badge icon (label illegible; presumably the emblems).
- Under the tabs, three areas:
  - left: sub-category list for the tab (for Weapons: "Deck Gun", "Light Flak") with scroll
    arrows;
  - a header bar showing the currently fitted item (e.g. a 2 cm flak model);
  - centre: list of available variants (three 2 cm flak variants, one a twin mount; one entry
    greyed, presumably unavailable) with scroll arrows;
  - right: a data sheet for the highlighted item: name, then lines such as calibre, breech
    type, traverse (360°), elevation range, rate of fire, clip size, reload time, and a
    descriptive note.
- Back arrow bottom left.

### Barracks options (p. 10)
- Replace crew losses.
- Add extra crew to the starting crew.
- Pre-arrange the crew in any configuration (assign men to compartments).
- Recruit experienced crew.

Screenshot (p. 10), "BARRACKS" screen (crew details in `crew-and-damage.md`):
- Title "BARRACKS" top right; the current date beneath it (example "Jan 1, 1943").
- Top left: crew-complement table for the boat (boat designation + type), columns **Min**,
  **Max**, **Crt** (current), rows **Sailors**, **Petty officers**, **Officers**, **Total crew**.
- Centre: side view of the boat. Above it, small slot boxes for crew stations on deck (one
  labelled flak gun, others for the tower/bridge watch and the deck gun; labels partly
  illegible), each with man-shaped slots.
- Below the hull: a row of **compartment boxes**, left to right: stern torpedo room, electric
  engine, diesel engine, stern quarters, command room, sonar/radio room, bow quarters, bow
  torpedo room. Each box has slots: filled slots show a portrait or a figure icon (some
  with small qualification symbols), empty slots a grey silhouette.
- Bottom left: three category buttons **Officers**, **Petty officers**, **Sailors**, and next
  to them a list of recruitable men (portrait, name, small qualification/rating icons).
- Bottom right: detail panel for the selected man: portrait, rank and name, a row of
  decoration/badge icons, a **qualifications** list (each with an icon) and figures such as
  experience, patrols and (probably) renown.
- Bottom strip: **RENOWN** with the player's current value (example a three-digit figure with
  two decimals, so renown is fractional).
- Back arrow bottom left.

### Player options (p. 10)
- Review the player's progress over the whole career, and patrol by patrol.
- View awards.
- Apply for **transfer to another flotilla**.
- **Promote** crew; **specialise** crew (the text also calls it "qualify"); **award
  decorations** to crew after each patrol.

Rules:
- The player receives **medals and ranks** during the campaign, based on specific conditions
  tied to combat service (conditions not given).
- Transfer may be requested **at any time** but is approved **only** if the player has proven
  to be a valuable commander (criterion not given).
- Between patrols, as crew gain combat experience, some can be promoted or qualified; this
  makes the crew **more resilient and more efficient**.
- After a good patrol the player may receive **decorations to hand out** to crew; they upgrade
  the men with various beneficial effects, potentially building an elite crew that greatly
  improves patrol performance.
- No screenshot of this screen.

### Career Options (p. 10)
- Set the **game difficulty**.
- Adjust **video** settings.
- Adjust **audio** settings.

Note the manual uses "Career Options" twice: as the heading for new-career setup (p. 7) and
for this settings sub-menu (p. 10).

## Saving and loading (p. 11)
- Saves belong to a **career profile**.
- Per patrol, **two automatic saves**: one before departing, one after returning.
- Manual saving during patrol is allowed; all saves are listed under that career profile.
- Starting a **new career with the same profile** discards all earlier saves of that profile.
- Loading: first pick an existing career profile, then a save; selecting a save shows a panel
  with relevant career details.
- Saves are kept in **chronological order**; loading an **earlier** save **deletes all later
  saves** of that career (no branching).

## Patrol-time interaction with HQ
See `sensors-and-radio.md` (radio messages: contact/patrol reports, new orders, escort to
base) — HQ may reassign the patrol grid or recall the boat.

## Open questions / inconsistencies
- Renown bonus for Academy graduation, renown prices, and the negative-renown end condition
  ("may") are not quantified.
- How base time beyond the two-week minimum is computed is not stated.
- How the four base sub-menus are reached from the office scene is not shown.
- Medal/rank conditions and the transfer-approval criterion are not given.
- "Specialize" (bullet list) vs "qualify" (prose) appear to mean the same crew action.
- The flotilla table has gaps (e.g. 2nd Flotilla 1939, 1st/2nd 1943); whether these are
  unavailable or just omitted from the manual is unconfirmed.
