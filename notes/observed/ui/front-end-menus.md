# Front-end menus (observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/main-menu/` (with cross-references to `load-screens/` and `career-menu/`), local only, not in git. |

Timestamps below are the screenshot file names (`19-22-26` = 19:22:26 on 2026-12-11). Positions are
fractions of the 1920×1440 screen (x from left, y from top). Compared with
`notes/manual/game-modes-and-menus.md` and `notes/manual/career.md`.

## Common style
- Typeface: a monospaced typewriter face with uneven, inked glyphs for menu entries and titles;
  a blackletter face for document letterheads; a plain narrow sans for body text on panels
  (tutorial text, career data sheets).
- Colour: muted grey-blue, sepia and brown tones. Normal text is cream/off-white; the
  highlight/hover/selected colour is a bright orange (also used for screen titles, arrows and
  numeric values).
- Screen title: orange, top-right (about x 0.78-0.98, y 0.02-0.04) on the "porthole" screens;
  top-left on the Naval Academy screen.
- Back button: left-pointing white triangle in a thin square outline, bottom-left (x ~0.01-0.05,
  y ~0.86-0.91) on every sub-screen. Not present on the main menu itself.
- Mouse cursor: a small light arrow pointer drawn by the game.

## Main menu, `19-22-26` and `19-22-27`
Layout (the shared "porthole" scene, reused by Options, Credits, Single Mission and Profiles):
- Background: left, a grey photo-like view of submarine pipework, valves and gauges with a lamp at
  the top; a translucent blue-grey band covers the lower-left (about y 0.23-0.80). Right, a big
  round steel porthole frame (screws, an engraved magnification mark, a lens-maker plate and
  serial-number-like engraving, partly cropped at the right edge) containing a sepia, film-grain
  moving picture of a ship at sea seen through a periscope-style vertical crosshair line. The
  picture differs between screenshots (a different ship or angle each time, later a surfaced
  submarine and a ship's bow), so it is a looping or rotating video (our note).
- Top bar (y 0-0.04): a worn grey strip. Left: "<rank>: <profile name>" (Lieutenant Jr. plus a
  full name) in typewriter font. Right: orange title "MAIN MENU".
- Menu list, left, x ~0.07, one entry per ~0.052 of height starting y ~0.36, in order:
  1. NAVAL ACADEMY
  2. CAREER
  3. SINGLE MISSION
  4. MULTIPLAYER
  5. MUSEUM
  6. OPTIONS
  7. CREDITS
  8. EXIT GAME

  Cream text, large (~0.04 of height), wide letter spacing. The hovered entry turns orange
  (`19-22-26`: CREDITS highlighted, pointer just below it).
- Bottom strip (y ~0.93-0.97): a cream paper-textured banner holding a single line of typewriter
  text that scrolls or types in from the right edge (captures show it cut off at different
  lengths: "Who wants to be vi..." and "Who wants to be victorious"). Apparently a tagline or quote
  ticker (our note); only its first words are legible.
- Bottom-right corner (x ~0.97, y ~0.98): tiny version label (the version label shown in the menu; small, partly legible).

Comparison: **confirms** the manual's modes (Naval Academy, Career, Single Missions, Multiplayer,
Museum; the Mission Editor is separate and not on the menu). **New**: the menu also has OPTIONS,
CREDITS and EXIT GAME; the manual never shows the Main Menu (its open question). The entry reads
"SINGLE MISSION" (singular) here, "Single Missions" in the manual. The profile name and rank in
the top bar confirm the manual's inference that a profile with name and rank exists before the
Academy is played.

## Credits, `19-22-34`
- Same porthole scene; the top bar has no profile text, only orange "CREDITS" at the right.
- Porthole video: a close view of a freighter's deck and masts.
- Lower-left over the blue band: a centred two-line heading (the game title line and "CREDITS";
  title not transcribed here), then one developer line naming a studio belonging to the
  publisher. Small, dim, around x ~0.12-0.33, y ~0.68-0.79. Only this one line is visible in the
  capture (the list may scroll; not seen).
- Back button visible; the banner is empty apart from a faint scribble at the far right.
- The observer (2026-12-15; Likely): the list scrolls by itself, slowly, a line taking about
  half a second to drift up; lines fade in at the bottom and out at the top; no scrolling
  or speed-up by the player; after the last line it starts again from the top and loops
  until the back arrow. A full pass is probably a minute or two (the line count is not
  known: `credits.crd` is not readable; the file is the same in the three sets).

## Options, `19-22-37`
Top bar: profile text (cut off by the title) and orange "OPTIONS". Left panel, from top:
- "Texts language": selector bar with orange left arrow, dark rounded value box "English", orange
  right arrow (y ~0.27-0.34).
- "Voices language": value box "German" (y ~0.37-0.44).
- "Keyboard language": value box "English" (y ~0.47-0.54).
- "Sound settings" (text link, y ~0.58) opens the Sound screen.
- "Video settings" (text link, y ~0.64) opens the Video screen.
- "Apply changes" (text link, y ~0.76).
- Back button. The porthole shows a freighter.

Comparison: **new**: three separate language selectors (text, voice, keyboard); the manual only
says audio and video are set from the career "Career Options" and never mentions a global
Options screen. Observed state: texts English, voices German, keyboard English (see install
state below).

## Sound settings, `19-22-39`
- Orange "SOUND SETTINGS" top right; no profile text.
- A check box "Music" (checked) at top left (y ~0.27), then four labelled round dials with a value
  readout to the right of each: General, Music, FX, Speech, all reading "0db" (all dial
  pointers in the same lower-right position). Dials at x ~0.27, y ~0.36, 0.46, 0.56, 0.67.
- "Apply changes" at y ~0.76. A small credit line bottom-right (x ~0.64-0.98, y ~0.89) about an
  open audio codec library and its foundation (Ogg Vorbis, 2004), so audio uses that codec
  (the string says so).

## Video settings, `19-22-41`
- Orange "VIDEO SETTINGS"; profile text (cut) at left.
- Check boxes (square with a tick when on): Event Camera (on), Full Screen (on), Synchronized
  (off), Texture Quality High (on). Stacked at x ~0.09, y ~0.36-0.50.
- "Particle Density": a horizontal slider (thumb at the far right) with the value "100"
  (y ~0.59-0.62).
- "Apply changes" at y ~0.76. The porthole shows a surfaced submarine from behind.

Comparison: **confirms** the manual's "video settings"; **new** the exact list. There is no
resolution field here (our note: resolution seems fixed or set elsewhere; the captures are
1920×1440, so a 4:3 mode is in use).

## Museum entry
Selecting MUSEUM shows a loading screen (`19-22-48`, see `loading-screens.md`); the Museum
itself is in a different screenshot folder and is not covered here.

## Multiplayer, `19-23-26`
- Different scene from the porthole screens: a sepia photo of submarines in a concrete pen,
  overlaid with a vertical-line (scan-line) translucent panel on the left (x 0.07-0.50) and a
  dark panel on the right with columns of faint blackletter characters (decorative, no readable
  text).
- Orange "MULTIPLAYER" top right (y ~0.04). No top profile bar.
- Two entries bottom-left, cream typewriter text: "LAN GAME" (y ~0.67) and "PLAY ON" followed by
  the publisher's online service name (y ~0.74).
- Back button. A wide empty translucent bar along the bottom right (x 0.51-0.98, y ~0.82-0.93),
  probably a message/info strip (our note).

Comparison: **confirms** LAN and online play (manual p. 11); the online service is the
publisher's own. Whether it still works is unknown (not tried).

## Single Mission sub-menu, `19-23-29`
Porthole scene, profile text top left, orange "SINGLE MISSION" top right. Two entries, left,
x ~0.08: "SINGLE MISSIONS" (y ~0.44, orange = hovered, pointer on it) and "SAVED MISSIONS" (y ~0.49).
The porthole shows a ship's superstructure.

Comparison: **new**: the manual describes only a "Single Missions" screen; it does not mention
this sub-menu or a separate saved-missions entry.

## Single Missions screen, `19-23-30`
- Full-screen desk scene (not the porthole): left a typed briefing sheet on cream paper with a
  ship photo paper-clipped at the top and a blackletter letterhead; right a clipboard on dark
  brown leather; a pocket compass at bottom centre (x ~0.57, y ~0.9). Orange title "SINGLE
  MISSIONS" at the top of the clipboard (x ~0.76-0.98, y ~0.07).
- Mission list (clipboard, upper part), cream typewriter text, selected entry orange, up/down
  orange triangles at the right (x ~0.9, y ~0.19 and ~0.69). Ten entries: Barham, Bismarck,
  Courageous, Gibraltar, Happy Times, Malta, Narvik, Scapa Flow, U505, XXI. Selected: Barham.
- Boat list (clipboard, lower part, y ~0.72-0.82): "VIIC (1939)", "VIIC (1940)", "VIIC (1941)",
  the last one orange/selected, with its own scroll arrows (x ~0.9, y ~0.69-0.84). Entries are
  type plus year.
- Briefing sheet (summarised): the line "Eastern Mediterranean, November 1941"; a BRIEFING heading
  with two paragraphs about a historical battleship sinking by a named U-boat commander and his
  four-torpedo salvo; "PRIMARY OBJECTIVE: Sink any British capital ship".
- Bottom-left of the sheet: "Regulars Crew" and "Realism 29%" (small sans text, x ~0.09,
  y ~0.88-0.93).
- Bottom-right: "Change Realism" (cream sans text, x ~0.69, y ~0.94) and a framed "Start" button
  in blackletter (x ~0.83-0.92, y ~0.90-0.96). Back button bottom-left.

Comparison: **confirms** the manual's layout (briefing left, mission list upper right, boat list
lower right, Start bottom-right) and the ten entries. **Differs**: entry names are shorter
("Barham" vs "Barham Sinking", "Malta" vs "Malta Convoy", "U505" vs "Capture of U505"); the
manual's selected entry was "Happy Times", here "Barham". **New**: a crew-class line ("Regulars
Crew"), a realism percentage and a "Change Realism" action (the manual says it does not describe
how difficulty is set outside a career; this shows it). The boat list here shows three VIIC
years (list contents presumably depend on the mission, our note).

Later observations of the same page: an agent playing the original stock game (2026-12-12,
test missions of July 1941 with a VIIC) saw the same window "VIIC (1939)", "VIIC (1940)",
"VIIC (1941)" with the last chosen, and up and down arrows beside it; the observer (2026-12-15)
reports that the XXI mission offers at least two XXI versions and some other boat. Our reading
(`notes/content/rules/boats.md`, "The single missions' boat list"): the list is the same for
every mission, the data's boat versions in each year they have a fit for, scrolled to the
mission's boat in the mission year.

## Profiles, `19-23-36`
- Porthole scene, profile text top left, orange "PROFILES" top right.
- Left panel: "Profiles list" heading (y ~0.28) over a dark list box (x 0.09-0.36, y 0.30-0.56)
  containing one entry (the existing profile, orange) with up/down orange triangles at the right;
  "Delete profile" (y ~0.58); "Enter new profile" (y ~0.67) with a text input box showing the
  existing profile's name and an "Accept" link to its right (y ~0.71).
- How this screen was reached is not visible (our note: probably by clicking the profile name in
  the top bar).

Comparison: **confirms** the profile concept implied by the manual; **new**: creation by typing a
name, deletion, and a list.

## Mission Summary, `19-26-13`
By file order it appears after the interior/exterior views, i.e. on leaving a mission.
- Full-screen dark blue-grey underwater-looking backdrop with a thin light frame (about 0.02
  inset) and a faint submarine hull in the middle.
- Orange heading "Mission Summary" (x ~0.05, y ~0.27); white typewriter list: "Mission ended";
  Allied tonnage sunk 0; Axis tonnage sunk 0; Neutral tonnage sunk 0; Allied units lost 0; Axis
  units lost 0; Neutral units lost 0; Starting crew "23 healthy, 0 wounded, 0 dead"; Ending crew
  "23 healthy, 0 wounded, 0 dead" (values in a right-aligned column at x ~0.55).
- Bottom-right: "Continue mission" (cream) and "Exit To Menu" (orange, hovered) (x ~0.74-0.97,
  y ~0.85 and ~0.92).
- Crew 23 matches the total seen in the Barracks (see `../career/career-menus.md`) (our note).

Comparison: **new**: the manual describes no end-of-mission screen.

## OpenSH's leave question and results page in GWX (the observer, 2026-12-18)
Two screenshots of OpenSH (not the original) on GWX, after the academy's "Torpedo Course":
- The leave question (pause menu, Exit Patrol): the title "You will abandon" in the large
  typewriter font ran past the left of the box's frame with its second line cut to the tops
  of its glyphs; the frame showed only its top and right edges and sat right of the text;
  "Abandon mission?" was centred on another axis than the frame; Yes and No sat at the far
  left of the box. The observer's words: "gwx off center exit mission dialog".
- The results page after it: the objective lines touched the top-left corners of their red
  boxes; on the "Starting crew" row "U-Boat abandoning mission." was drawn over "42 healthy,
  0 wounded, 0 dead"; a grey vertical bar ran down the left of the screen. The observer's
  words: "the text in objectives is probably also offcenter here".
- (our note, from the data) GWX's layout places the message box's group at the canvas origin
  (stock and OAE near the centre of the 1024x768 canvas), its frame half off the canvas, its
  two buttons at the box's left, and its frame is a 296 x 142 picture drawn unstretched.
  The results page's item 0x20000020 is two lines high, right-aligned, with the value
  column's right edge and its top on the "Starting crew" row in all three sets. GWX's grey
  bar is the left edge of the page's own full-screen frame (`scrollt_b`, x 20 on the
  1920-wide canvas), drawn as the data has it.
- (our note) The analysis team's answers (twoteam/answers_round9_misc.md exitdialog (A),
  round 9) replace OpenSH's own placement: the box's group stands at (320, 300) of the
  1024 x 768 layout counted from the bottom whatever its layout `Pos`, the answers are placed
  by their number, the title and text never shrink (a two-line title shows its first line);
  the end page's headline is item 0x20000005 ("U-Boat lost." 569 for a mission left at sea
  outside a career), and 0x20000020 holds the crew lines of string 513. OpenSH now follows
  them. Against the earlier centred box, stock's and OAE's box moves left and down on a
  1024 x 768 canvas (frame x 300 from 364, top 326), GWX's comes onto the canvas at the same
  place. String 513 writes the counts with `%2d`, so a one-digit count is padded ("23
  healthy,  0 wounded,  0 dead"); the Mission Summary notes above write single spaces (the
  transcript's spacing, not checked against the picture).

## Naval Academy, `19-26-15`
- Different scene: a sepia photomontage of a crew on a boat deck with an officer portrait at the
  right edge; dark translucent vertical panels and a scan-line strip at the left.
- Orange "NAVAL ACADEMY" top-left (x ~0.07, y ~0.03). Back button bottom-left.
- Left menu (x ~0.20-0.44, y ~0.48-0.74), each entry on a dark band: Navigation, Naval Artillery
  (hovered, orange), Flak Artillery, Torpedoes, Convoy Attack.
- Right: a cream certificate sheet, slightly rotated, over a second sheet: blackletter heading
  (the naval high command), a relief eagle emblem, the blackletter word "Name" and below it the
  player's rank and name in orange, then five lines each with a German training-establishment
  name and an orange "No exam yet": a U-boat training division at Neustadt, a ship artillery
  school at Kiel, a naval anti-aircraft school at Schwenemuende, a torpedo school at
  Flensburg-Muerwik, and the 24th U-boat flotilla; a stamp/seal and signature at the lower right.
- Line order matches the menu order (our note: one line per course).

Comparison: **confirms** the manual's description almost line by line (five courses, certificate,
"No exam yet", stamp, name field).

## Naval Academy course screen, `19-26-16`
Opened for "Navigation".
- Sepia background with a chart grid and a photo of a gun crew; wide translucent bands.
- Top: course name "Navigation" (orange, x ~0.12, y ~0.09) and "Results: No exam yet" (orange,
  right, y ~0.09).
- Three options (cream typewriter, x ~0.12): "Training" (y ~0.24), "Exam" (y ~0.30), "View
  Tutorial" (y ~0.36).
- A framed panel "Technical Manual" (x 0.10-0.90, y 0.43-0.90) with short sans text titled "Speed
  Control", two paragraphs (about the speed telegraph dial at the lower right of the interface,
  left-click in the marked area, ahead steps on the left and astern on the right, the chief
  engineer sets the engine speed). "Previous" and "Next" links at the bottom of the panel (y ~0.87).
- "Start" button with a small boat icon, bottom right (x ~0.78-0.86, y ~0.93-0.98). Back button.

Comparison: **confirms** training and exam per course; **new**: a third option "View Tutorial"
showing paged "Technical Manual" text.

## Navigation flow (by timestamps)
| Time | Screen |
|------|--------|
| 19:22:20 | Start-up loading screen with game logo (`loading-screens.md`) |
| 19:22:26-27 | Main menu (hover Credits, then idle) |
| 19:22:34 | Credits |
| 19:22:37 | Options |
| 19:22:39 | Sound settings |
| 19:22:41 | Video settings |
| 19:22:48 | Museum loading screen |
| 19:22:53-19:23:20 | Museum (other folder) |
| 19:23:26 | Multiplayer |
| 19:23:29 | Single Mission sub-menu |
| 19:23:30 | Single Missions |
| 19:23:36 | Profiles |
| 19:23:41 | Career setup (`../career/career-menus.md`) |
| 19:23:43-19:24:17 | Career menu and sub-screens, difficulty |
| 19:24:20 | Patrol loading screen |
| 19:24:26-19:25:34 | Interior and exterior views (other folders) |
| 19:26:13 | Mission Summary, then Exit To Menu |
| 19:26:15-16 | Naval Academy and Navigation course screen |

The exact transitions between consecutive screens (which click led where) are not visible.

## Install state and mod signs
- The version label shown in the menu (tiny, bottom-right): appears to be a version or patch number.
- Voices language German with texts English (an install with German speech, or a mixed-language
  state).
- No mod-pack branding, extra menu entries or third-party overlays are visible on any front-end
  screen; the menu has the plain stock entry set.
- Runs full-screen at 1920×1440 (4:3).

## Open questions
- How are the Profiles screen and the Career flow reached from the Main Menu (top-bar name click?).
- Is the main-menu ticker a fixed quote or a rotating list? Full text not captured.
- What does "Synchronized" in Video settings do (our note: vertical sync)?
- Are Options values applied only on "Apply changes"? Not tested.
- Does "SAVED MISSIONS" list the saves described in the manual's save/load section?
- What are the alternatives to "Regulars Crew" in Single Missions?
- What does the version label shown in the menu correspond to? Not stated on screen.
