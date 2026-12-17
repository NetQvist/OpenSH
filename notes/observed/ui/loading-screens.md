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
twoteam/answers_round3_misc.md 10.5 (A) reads the museum `Media.cfg` `Path` as a route with y counted upwards from the bottom edge and a default `59,690 250,690 550,690`. The observation above (the red fill grows inside the picture's own empty frame, stock at about 0.90 of the screen height from the top, which is the default's y 690 counted from the top) disagrees with that axis, so the observed fill inside the picture's frame is kept where no `Path` is active, and an active `Path` is drawn as the answer says (bottom-up; GWX's y 1001 is off-screen either way). The disagreement is a question for the analysis team (`tools/local/twoteam/questions-for-analysis-team.md`, "r3misc").
