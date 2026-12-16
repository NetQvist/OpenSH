# External cameras (the free camera and the ship camera)

| | |
|-|-|
| **Status** | The observer's account, from play of the original; values fitted by OpenSH are marked |
| **Provenance** | The observer, 2026-12-13 (stock data, a Type VIIC at the surface; figures as reported), with the observer's request of the same day for the left drag and Home / End (below). Replaces the F12 row of `../ui/stations.md` where they differ. |

## The free camera (F12)
- F12 alone gives the free camera, labelled EXTERNAL VIEW at the top left (menu string 3701).
  It starts above the boat looking forward along it past the bow, level, with the fore
  casing running down to the bottom of the view and the stem about 10-15° below the horizon
  (measured on the first frame); it holds its place in the water: the boat drove off at
  flank and left it behind. Our first start, 3 m above the sea, showed the inside of the
  hull in a seaway (the observer, 2026-12-13).
- **Up arrow** moves forward and accelerates with the time held, faster than proportionally:
  0.2 s still over the fore deck; 0.6 s just short of the stem; 0.7 s about a boat's width
  ahead of the bow (the stem about 30-35 m ahead of the start).
- **Down arrow** moves back: 0.25 s brought it back to about the tower.
- **Left arrow** turns on the spot, slowly and smoothly: about 3.3 s for 180 degrees, 2.75 s
  fell short. Right presumably the other way.
- **End** lowers in steps, about one per 0.1 s of key: the first near the water, the second at
  the waterline, the third under it (under water the view is blue-grey). **Home** raises.
  The observer asked (2026-12-13) that OpenSH move the height smoothly at the same average rate
  (1.5 m per 0.1 s held) instead of in steps.
- A left-button drag tilts the view up and down. The observer asked (2026-12-13) that holding the
  left button turn the free camera left / right and tilt it up / down with the mouse, not
  inverted (mouse left turns left, mouse up looks up).
- The arrows move the camera **the way it faces**, not along the boat: after a half turn Up
  carried it aft over the tower, after a quarter turn Up carried it out to the side; Right
  for the same time undid Left closely (observed by an agent playing the original stock game,
  2026-12-13). Still open: how far a drag tilts the free camera, and whether Up then follows
  the tilted view; whether holding Up reaches a top speed.
- The letter keys stay boat orders in the free camera (S surface, A depth report, Q open the
  tubes, E an order, the number keys speed; W does nothing): the camera does not use them.

## The ship camera (F12, then comma)
- Labelled SHIP CAMERA (menu string 3714), fixed on the boat and moving with it.
- It starts on the ship's **starboard side, bow to the right**, a little above the water;
  the **comma** key steps it to the next ship of the mission and it stays the ship camera
  (with four boats it stepped through only three) (observed by an agent playing the original
  stock game, 2026-12-13, local observation folders `camera` and `daylight`).
- Its start framing on the eight stock boats (Types IIA, IID, VIIB, VIIC, IXB, IXC, IXD2,
  XXI at 1024 × 768; the observer, 2026-12-15, one screenshot per class): the boat seen
  side-on from above, filling about 645-670 px of the 1024 px width whatever its length (the
  IIA as large as the XXI), the horizon about 60-75 px below the top of the picture. So the
  start distance scales with the boat's length; the view looks down about 22 degrees at
  our 50 degree vertical field (the angle depends on the field, which is not observed).
- A left-button drag swings it round and over the boat (a short upward drag gives a high view
  looking down about 45 degrees). **Home** moves it away from the boat.
- The wheel, PgUp / PgDn, Ins / Del and right or middle drags do nothing.

## OpenSH (`src/crates/opensh/src/view.rs`)
Fitted to the account: start 5 m ahead of the reference point and 3 m above the sea; forward
distance `78 t^2` (acceleration 156 m/s^2: 3, 28 and 38 m at 0.2, 0.6, 0.7 s; back 0.25 s is
about 5 m, the tower), capped at 150 m/s (*our choice*); turn 55 deg/s (0.96 rad/s: 180 deg in
3.3 s, 150 deg in 2.75 s); End / Home move the height smoothly at 15 m/s, the account's average
rate of 1.5 m per 0.1 s held (the observer's request, 2026-12-13; the original steps through
3, 1.5, 0 and -1.5 m); a held left drag turns and tilts the free camera, not inverted (the observer's request,
2026-12-13); ship camera
45 deg in about 150 px of drag, Home 30 m/s (*our choice* of speed), off the starboard
beam at 1.28 boat lengths (90 m until the length is known) and 0.37 rad up at the start
(fitted at our field of view to the 2026-12-15 screenshots above: the VIIC 644 of 1024 px,
the horizon 67 px below the top against 57-76 observed), comma
stepping through the live ships and boats (the own boat included) and starting again on
the next one's beam.
The arrows move along the view direction (observed, above). *Our choices* (the account is
silent): the wheel
moves the free camera 10 m a line and Shift / Ctrl scale its speed; the numpad keys
7/1/8/2/4/6/9/3 duplicate the arrows (the original's defaults, `notes/content/rules/commands.md`);
End moves the ship camera closer; comma
outside the free and ship cameras and period keep the older behaviour (focus the previous /
next unit). With the realism option "No external view" ("Only camera modes that are
connected to the u-boat will be available", its text) F12 gives the ship camera on the boat
and comma / period do nothing (*ours*: the original's answer is not observed).
Conflicts with older notes: the `../ui/stations.md` F12 row (arrows orbit, `<` beside the own boat)
is superseded; the free camera used to start at the orbit eye, move horizontally at 15 m/s and
turn at 0.9 rad/s.
