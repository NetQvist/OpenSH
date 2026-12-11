# Game modes and front-end menus

| | |
|-|-|
| **Status** | Confirmed (stock manual); in-game behaviour still to be observed |
| **Provenance** | Stock English game manual, printed pages 2–11 (contents, introduction, getting started, game modes), plus single mentions on pp. 21, 38, 40; read 2026-12-11. Paraphrased, not copied. Screenshot descriptions are from the manual's low-resolution grey-scale images; small text in them is partly illegible and marked as such. |

Page numbers in all `notes/manual/` files derived from this manual are the manual's printed
page numbers (the PDF holds two printed pages per sheet).

## Manual structure (p. 2)
The table of contents gives the chapter order, which mirrors the game's own feature set:
Introduction (3); Getting started (4: requirements, install, uninstall, running); Game modes (5:
Naval Academy 5, Single Missions 6, Mission Editor 6, Career 7, Multiplayer 11, Museum 11);
Commanding the U-boat (12: main interface 12, moving around 15, station descriptions 16,
officer orders 28, torpedo attacks 38); Boat, vehicle and weapon data (44: boat types 44–50,
torpedoes 50, deck guns 53, machine guns 53); Threats (55: escorts, aircraft, warships 55,
merchants, enemy sensors 56, ASW weapons 57). Support / warranty pages are not noted.

## Setting (introduction, p. 3)
Only what defines the game's scope:
- The player commands a German U-boat in the Second World War; the story frame opens in
  **August 1939** and the war lasts until 1945 (see the fixed end date in `career.md`).
- Main theatre framed as the Atlantic, the goal being to cut Britain's sea supply lines.
- The Type XXI is presented as the late-war technological high point (entered service but
  saw no combat historically); it is one of the playable types (see `uboat-types.md`).
- Allied ASW technology improves over the war (reflected in the later-start-is-harder rule,
  `career.md`).

## Start-up and installation facts (p. 4)
- Launching the game plays an **intro video**, then shows the **Main Menu**, from which every
  feature is reached.
- Uninstalling removes the game and its components but **keeps saved games**, i.e. saves live
  apart from the install's own files (where exactly is not stated).
- The original shipped on DVD with copy protection; irrelevant for the new engine.
- Original hardware target, for scale only: Windows XP/2000; 1.4 GHz CPU (2.0 GHz
  recommended); 512 MB RAM (1 GB recommended); DirectX 9 GPU with 64 MB (128 MB
  recommended); DirectX 9 sound card; 2 GB disk. Only certain GPU families of the time were
  supported.

## Main menu modes (p. 5–11)
The manual does not show the Main Menu screen itself; the modes it names:

| Mode | Summary | Notes in |
|------|---------|----------|
| Naval Academy | Five tutorials, each playable as *training* or *exam*. | below |
| Single Missions | Individual missions and historical scenarios, including user-made ones. | below |
| Mission Editor | Separate executable, not part of the game front end. | below, `mission-editor-*.md` |
| Career | Dynamic campaign. | `career.md` |
| Multiplayer | LAN and online sessions. | below |
| Museum | Viewer for the aircraft, ships and submarines in the game. | below |

Common front-end look (from all screenshots, pp. 5–11): full-screen, period-styled scenes
(paper documents, office, blueprint-like boards); the screen title in small capitals in the
top-left or top-right corner (e.g. "NAVAL ACADEMY", "CAREER", "CAREER MENU", "BARRACKS");
a **back button** (left-pointing arrow) in the bottom-left corner of every menu screen.

### Naval Academy (p. 5)
Five tutorials, each covering a group of skills:

| Course (menu label) | Topics |
|---------------------|--------|
| Navigation | heading control, speed control, diving control |
| Naval Artillery | deck-gun aiming, deck-gun ammunition management |
| Flak Artillery | flak-gun aiming |
| Torpedoes | periscope use, torpedo-tube management, torpedo attacks |
| Convoy Attack | positioning while submerged, target priority, avoiding detection |

Rules:
- Every tutorial can be played as a **training** session or an **exam** session.
- An exam gives **pass or fail** plus a **quality rating** (scale not stated).
- A failed tutorial can be retried; only the **best result per tutorial** is stored.
- Passing ("graduating") **all** tutorials gives **bonus renown** when a career is started
  (amount not stated; see `career.md`).

Screenshot (p. 5), Naval Academy screen:
- Title "NAVAL ACADEMY" top left; back arrow bottom left.
- Left: vertical text menu with the five course names (Navigation, Naval Artillery, Flak
  Artillery, Torpedoes, Convoy Attack) on a dark semi-transparent band over a photo
  background.
- Right: a paper **certificate** from the naval high command (heading, eagle emblem) with a
  "Name" field holding the player's rank and name (e.g. "Lieutenant Jr." + surname), then
  five lines, one per course, each naming a historical German training establishment
  (U-boat training division, ship artillery school, naval anti-aircraft school, torpedo
  school, a training flotilla) followed by a result column; in the screenshot every line
  reads roughly "No exam yet". A stamp/seal sits at the bottom right of the certificate.
- Implies a **player profile with name and rank exists before the Academy** is played (how it
  is created is not described; see career profiles in `career.md`).

### Single Missions (p. 6)
- Gives access to individual missions and historical scenarios; also the place where missions
  made with the Mission Editor or downloaded from the Internet are launched (they appear in
  the same list).
- Two main parts: the **mission list** (upper right) and a **short description** of the
  selected mission (left side).
- A **scrolling list in the lower part** lets the player pick a different U-boat model than
  the one the mission's author chose.
- Single missions also run on the **dynamic campaign engine**: the sea is populated
  automatically with historically accurate traffic around the scripted content, so mission
  makers need not place it all by hand (p. 6).

Screenshot (p. 6), Single Missions screen:
- Styled as a desk: left a typed briefing sheet under a photo of a ship held by a paper clip;
  right a clipboard; a compass ornament at bottom centre; title (partly hidden, "…GLE
  MISSIONS") top right.
- Briefing sheet (left): naval high command letterhead, then a location/date line (e.g. a sea
  area and month/year), a "BRIEFING" heading with several paragraphs of situation text, and a
  "PRIMARY OBJECTIVE" line (in the example: sink a given tonnage of merchant shipping).
- Clipboard (right), upper part: the mission list, with up/down scroll arrows. Ten stock
  entries visible: Barham Sinking, Bismarck, Capture of U505, Courageous, Gibraltar, Happy
  Times (highlighted/greyed = selected), Malta Convoy, Narvik, Scapa Flow, XXI.
- Clipboard, lower part: the boat-type list with its own scroll arrows; entries are a type
  with a year in brackets (e.g. "IID (1945)", "VIIB (1939)", "VIIB (1940)"), so a boat choice
  is a **type + year configuration**; the current one is circled.
- "Start" button bottom right; back arrow bottom left.

### Mission Editor (p. 6)
- For more than the bundled single missions, the manual names two tools: first the simpler
  **mission generator**, then the **Mission Editor** for more complex work.
- The Mission Editor is a **separate executable** shipped with the game. It can create a
  mission from scratch or edit the **campaign data** of the dynamic campaign.
- Warning: back up anything edited, since bad edits can leave the install unusable.
- Its full documentation is a separate document on the game disc (covered in
  `mission-editor-overview.md` and the other `mission-editor-*.md` files).
- Where the mission generator is reached in single-player is **not stated**; the only
  described use is the multiplayer host setup (below). Open question.

Screenshot (p. 6), Mission Editor (a Windows desktop application, not a game screen):
- Menu bar and toolbar at the top, including date/time entry fields and play/stop-style
  controls at the right of the toolbar.
- Large central map view (a coastline with terrain shading, unit markers and dotted route
  lines), with a small elevation colour-scale legend in the bottom-left corner.
- Right: a docked tree pane with tabs along its top; the tree lists nationalities as folders
  (one expanded, showing many unit classes).
- A modal properties dialog over the map's left side (group name, leader unit, speed and
  heading, waypoint button, entry and exit date/time fields, spawn-probability style fields,
  OK/Cancel). Field labels are mostly illegible; see `mission-editor-interface.md` for the
  authoritative description.

### Multiplayer (p. 11)
- **LAN**: up to **8** players. **Online** (via the original publisher's service): up to **4**.
- Two modes:
  - **Scripted missions**: the game ships one, covering a series of famous convoy battles;
    more can be made with the Mission Editor.
  - **Generated missions**: built from the campaign data by the mission generator; the host
    sets options such as mission start date, enemy type and experience, U-boat start
    positions "and more" (full option list not given).
- No screenshot of the multiplayer screens.

### Museum (p. 11)
- Browse the aircraft, ships and submarines in the game ("know your enemy").
- Units are sorted by **nationality** and **type**; for a given class/model the player can
  also see which **armament versions** were used over the war.

Screenshot (p. 11), Museum screen:
- Top ~60 %: 3D view of the selected unit (in the example an aircraft over water).
- Bottom: five columns, left to right, each a list with up/down scroll arrows:
  **Nationality** (e.g. German, Greece, India, Italian, Japan, Netherland, New Zealand,
  Norway, Poland, …; list continues), **Category** (Warships, Merchants, Aircraft),
  **Class** (aircraft entries carry a role suffix such as level bomber, dive bomber, fighter
  bomber), **Versions (Year)** (one row per year, e.g. 1939–1945), and **Info** (text area,
  empty in the screenshot).
- Back arrow bottom left.

## Difficulty / realism as mentioned in this manual
The manual has no dedicated realism-options chapter. Mentions:
- The career base-menu "Career Options" sets the difficulty plus video and audio settings
  (p. 10; see `career.md`). How difficulty is set outside a career is not described.
- Realism settings change how information is displayed on the navigation map (p. 21).
- On lower difficulty, target data is gathered and sent to the TDC automatically when the
  crosshair passes over a target; on the "Historical" setting each step is manual (p. 38, 40).

## Open questions / inconsistencies (this file's pages)
- The Main Menu screen and its exact entries/order are never shown or listed.
- How a player profile (name, rank on the Academy certificate) is created is not described.
- Exam "quality evaluation" scale and the Academy renown bonus amount are not given.
- The mission generator is mentioned for single missions (p. 6) but only described for
  multiplayer (p. 11).
- Multiplayer host options are given only as examples ("and more").
