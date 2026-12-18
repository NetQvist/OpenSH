# Loading screens (observed)

| | |
|-|-|
| **Status** | Confirmed (observed) for what is visible; interpretation marked "(our note)" |
| **Provenance** | User screenshots of the running original game, 2026-12-11, 1920×1440, analysed 2026-12-11. Screenshots: `tools/local/observations/2026-12-11/load-screens/` (3 images), local only, not in git. |

Positions are fractions of the 1920×1440 screen. Three distinct loading screens were seen.

## 1. Start-up loading screen, `19-22-20`
- Black background with a soft teal radial glow in the centre.
- Centre (y ~0.38-0.62, spanning x 0.11-0.90): the large game logo (heavy weathered metal-letter
  title above a thin submarine silhouette, with a round roman-numeral emblem in the middle). Not
  transcribed here (naming rule).
- Progress bar: a long thin horizontal bar, x ~0.29-0.70, y ~0.88-0.91, thin light outline, dark
  inside, filled from the left with a dark red fill (about 22 % full in the capture).
- Bottom: a two-line centred copyright/trademark notice (2005; names the publisher and its
  trademarks) in small bold sans text, y ~0.94-0.97, and the publisher logo (round swirl mark with
  wordmark) bottom-right (x ~0.88-0.97, y ~0.89-0.97).
- No text about what is being loaded, no tips, no percentage number.

## 2. Museum loading screen, `19-22-48`
- Black background; at the left a vertical dark-grey strip with fine vertical lines (x 0.05-0.16)
  and a pocket stopwatch with a pair of drawing dividers, top-left. The word "MUSEUM" is
  overlaid in huge semi-transparent capitals across the middle, over a photo collage: a
  neoclassical columned building, a street scene (left), an old group photo of uniformed crew
  (right), officers at the top right, and a sepia photo of a surfaced submarine at the bottom
  right with a wooden pipe lying over it. The same word in small spaced blackletter sits under
  the building (x ~0.13-0.33, y ~0.8). Faint columns of blackletter glyphs decorate the area right
  of centre (no readable text).
- Progress bar in the same style as screen 1 but at lower left: x ~0.05-0.60, y ~0.89-0.92, dark
  red fill, about 45 % full.
- No other text (no tips, no percentage).

## 3. Patrol (career) loading screen, `19-24-20`
- Same collage family: black background, stopwatch strip top-left; a stylised montage (a
  submarine with a torpedo, an explosion, an aircraft silhouette, and large worn stone-textured
  lettering cropped at the right edge, showing only "UB", presumably the start of a longer word
  (our note)) in the left half.
- Right half: a cream paper sheet with a pencil at the top and a paper clip at the top-right, a
  blackletter letterhead of the U-boat command, a faint round seal watermark, and a short typed
  data block (x ~0.63-0.95, y ~0.25-0.36):
  - Submarine Type: IIA
  - Departure Point: Long 8° 09' E, Lat 53° 33' N, heading 66°
  - Grid (Patrol Area): AN47
  - Starting Base: Wilhelmshaven
  - Return To Base: Wilhelmshaven
- A pipe (lower right) lies over a stack of old ship photos.
- Progress bar at the same lower-left place as in the Museum screen, dark red fill, about 11 %
  full.
- The data block has the same content as the "Campaign" patrol-start page (`../career/career-menus.md`,
  screenshot `19-24-08`), so the loading screen reuses it (our note).

## Common design
- Style: black with sepia collage elements; a stopwatch and a pipe recur as props.
- Progress bar: one thin, outlined, horizontal bar with a dark red fill growing left to right; no
  numeric percentage, no spinner, no "Loading" text visible.
- Text: only static content (logo and legal line, or mission data on a paper sheet). No gameplay
  tips or rotating hints seen.

Comparison with the manual: the manual notes only an intro video before the Main Menu (p. 4).
**New**: loading screens exist for start-up (with logo), for the Museum and for a patrol launch,
and the patrol one shows the departure data.

## Data cross-check (pictures, from the bytes)
The empty bar frame is part of each loading picture, at a per-data-set place: stock lower left
(canvas y ~0.90), OAE in the middle left (y ~0.49-0.54, user screenshot 2026-12-12: the fill
must sit inside that frame, not at the stock place), GWX lower left, shorter than stock's.
Rectangles per picture: `notes/formats/cfg.md`.

## Install state
Nothing mod-related visible; the start-up screen shows the stock logo and a 2005 copyright line.

## Open questions
- Does the start-up logo screen come before or after the intro video?
- Are there loading screens for Single Mission and Naval Academy? Only Museum and a career launch
  were captured.
- Is the artwork chosen per mode or random? Three images from the same family were seen.
- Does the cropped "UB" lettering in screen 3 form a longer word?

## Specification used where it disagrees (2026-12-18)
twoteam/answers_round4_misc.md (10.5, A) reads the loading bar as a route with y counted downwards from the top of the 1024 x 768 frame and the built-in default `59,690 250,690 550,690` (GWX `59,999 ...`), drawn at its own place and not tied to the picture. For stock it agrees with the observation above (the fill in the painted frame, 690 from the top). For OAE the observation (a user screenshot of 2026-12-12) put the fill inside OAE's own frame (about 0.49 to 0.54 of the screen height, 378 of 768); the specification draws the line at 690, outside that frame, and OpenSH follows the specification. The observation stays recorded here; the disagreement is a question for the analysis team (`tools/local/twoteam/questions-for-analysis-team.md`, "r4misc").

Round 5 (twoteam/answers_round5_misc.md B 10.5): the rule stands and the disagreement is not reconciled (A?). All three OAE loading pictures (map, museum, single missions) carry the same empty frame at about 376-416 from the top and 56-594 across, and OAE's 41 x 36 dot fits that frame's height, so OAE's art is made for a line near 378; by the rule the original still draws the built-in default at 690 on every OAE screen (OAE's default route is still `59,690 250,690 550,690`, no OAE `Media.cfg` sets `Path`). The museum is no special case. OpenSH follows the rule; the observed fill inside OAE's frame stays recorded above. The route's points and dots are in the screen's own pixels from its top-left corner, unscaled; the picture and the end marker follow the 1024 x 768 layout.

Round 7 (twoteam/answers_round7_misc_water.md r5misc B 10.5 (A; A? the observation's screen)): reconciled. In the original the loading picture is drawn unscaled with its bottom-left corner in the screen's, while the route counts in screen pixels from the top; on a 1080-line screen the default line (690) lies 378 down the picture, inside OAE's frame, so the observed OAE fill fits if that screenshot was taken at 1080 lines (its screen size is not recorded). OpenSH lays the route on the picture for the data set's own screen height (stock 768, the packs 1080) and so draws OAE's line inside its frame, as observed. The stock screenshots above at 1920 x 1440 show the stock picture filling the screen with the fill in its frame: the install's compatibility fix scales the 1024 x 768 picture up (our note), which matches OpenSH's scaled picture.

## GWX's route off its frame (the observer, 2026-12-18)
The observer saw GWX's loading route lie off-centre in the empty frame of the mission loading picture (OAE's sat right). Measured in the pictures (data): GWX's mission and career map pictures (1440 × 1440, screen part 1440 × 1080) carry the frame's inside at x 80-832, y 964-993 (outline one texel round), the museum picture at x 295-1111, y 966-995; GWX's dot is 41 × 18. By the rule (twoteam/answers_round7_misc_water.md r5misc B 10.5 (A)) on GWX's 1080-line screen the default route (999) and the museum's `Path` (1001) put the dots at 999-1017 and 1001-1019, wholly under the frames, and x 59 and 211 in screen pixels start 21 and 84 texels left of them. No screen height puts both under the rule into the frame with a standard size (it would take about 1109 lines). Read on the 1024-wide canvas instead, the data's x fit the frames: 59 and 211 are the frames' left edges there (57 and 210), as stock's 59 is stock's. OpenSH therefore keeps the rule where it puts the dots in the frame (stock, OAE) and otherwise fits the route to the frame found in the picture: x on the canvas scaled with the picture, the dots' band centred on the frame's middle row when its middle lies outside the frame (GWX 970 and 972), moved sideways when it reaches past the sides. Presentation, the observer's view decides; the disagreement is a question for the analysis team (`tools/local/twoteam/questions-for-analysis-team.md`, "loadbar"). GWX's museum `Media.cfg` comment names the default as `59,690 250,690 550,690`, while the specification reads GWX's default as y 999. The analysis team's answer (twoteam/answers_round9_misc.md loadbar (A?), round 9): 999 is read in the pack (its change of stock's 690; the museum comment repeats stock's wording), and the original reduces a loaded picture to a power of two, so a 1440 picture becomes 1024 wide and the 768 lines shown carry its top 1080; on GWX's 1080-line screen y 999 then lies at about line 966 of the 1440 picture, inside the frame, and x 59 at about 83 against the frame's 80. OpenSH now lays the route that way; the frame fit stays as a guard and moves no set's route. Against the fitted placement GWX's dots move from 970 to about 966 (and 972 to about 969 on the museum picture), x unchanged; stock and OAE unchanged.

The observer also asked whether the packs' loading screens should be 16:9 (an OAE career loading screen on a very wide window, 2026-12-18). The pictures are 4:3 in every set: the textures are square with the picture in the top 4:3 (1024 × 768, GWX 1440 × 1080) and black below, and OAE's round seal is round only at 4:3. They stay 4:3, centred, sides extended (ADR 0008), on the packs' 16:9 layouts too.
