# Screens, barrier patrols and escort geometry (history)

| | |
|-|-|
| **Status** | Historical reference. Screening and barrier theory from the OEG; operational counts of escorts and losses are in `asw-operational-research.md` and `convoy-escort-practice.md`. |
| **Provenance** | All accessed 2026-12-19, own words. **[K]** Koopman, "Search and Screening", OEG Report 56 (1946), chs 7-9, `https://archive.org/details/searchscreening56koop` (scan OCR; figures lost, text equations checked by the worked examples). **[M]** Morse and Kimball, "Methods of Operations Research" (1946), §5.4.5, `https://archive.org/details/methodsofoperati02mors`. **[O]** OEG Report 51, chs 10 and 13, `https://archive.org/details/antisubmarinewar51ster`. Strength: primary wartime analysis; "derived" = our algebra. |

## 1. What a screen has to do [K]

- A convoy or task group is attacked in four steps: detect the formation, approach (tracking),
  fire, retire. An escort screen obstructs the second and third; an aerial escort also obstructs
  the first ("scouting effect") and the second ("screening").
- **Detection circle**: the largest of the ranges at which a submarine can see the formation
  (visual, radar, hydrophone) measured from a reference point in the formation. For convoys the
  radius R was usually 15-30 mi. Hydrophone ranges "not much more than 15 mi" in ordinary
  conditions, up to 50 mi in ideal conditions against a large, fast task force; radar on convoys
  did not exceed good daylight visual range; visual on a non-smoking convoy was limited only by the
  horizon in ideal weather but could be much lowered by haze and extended by smoke. See
  `visual-sighting-statistics.md` §7.
- **Torpedo danger zone** for firing probability P: the (moving) region around the formation from
  which a torpedo has at least chance P of hitting. Its size depends on torpedo type and
  speed, formation spacing, and firing error. Three torpedo kinds compared: fixed-depth
  (50 ft) with a set run (small lethal area, mainly the ship's plan), 5-ft contact (any ship along
  the run), and a homing contact torpedo that turns in whenever within 500 yd of a ship (largest
  lethal coverage). The "browning shot" (a salvo aimed at the convoy as a whole from a range) gives a
  large random-hit chance **[K]**.
- Worked case (one 43-kn contact torpedo at an 18-kn, 250-yd ship): the 25 % hit contour
  ranges from roughly 1,000 yd to 3,100 yd from the target depending on bearing **[K]**.
  Short-range shots (under ~1,000 yd) beat the random-column estimate since the boat picks a ship;
  at over 5,000 yd the estimate is too high since an aiming error can miss the whole convoy
  **[K]**.
- **Submerged approach region**: if the submarine's submerged speed is z and the convoy's speed u (z < u), the boat
  can only reach a firing position inside the region bounded by two tangents to the P-contour,
  drawn at angle β = arcsin(z/u) off the convoy's course on each bow. Outside that region a
  submerged boat cannot get in. For fast ships the screen only needs to cover the forward arc
  between these tangents; for a task force that may reverse course radically (carrier
  operations) a full circle, closer in front, is needed **[K]**.

## 2. Line efficiency and screen spacing [K]

- **Line efficiency** of a screen: chance that a submarine that crosses the line is detected. For
  escorts spaced S apart, each with sweep width W against the target, the efficiency is W/S when
  S ≥ W and 1 when S ≤ W (derived from [K]'s parallel-sweep reasoning).
- Typical screen: the line needed to shut the whole submerged-approach zone is so long that
  the escorts available reach only about **15 %** line efficiency (the source's illustration).
  Shortening the screen to cover only the contour where a hit chance is C = 10 % could give 25 %.
  Then a boat firing from outside has at most 10 %, and one that crosses has at most 75 %,
  against 85 % for a boat crossing the long, thin screen: the shorter screen is better. Contract
  it too far (C = 80 %) and the boat simply fires from outside with up to 80 %. The best screen sits
  where the chance of crossing undetected equals the chance of scoring from just outside **[K]**.
- Corrections that push the best screen further out: submarines care for their own safety, so
  firing from outside the screen is preferable to them (less likely to be attacked); the boat does
  not always score once it crosses (close-range hit chance g < 1); with several torpedoes
  the contours grow but so does close-range damage; boats prefer the ends (abeam) because they
  can escape after firing, and tracking boats tend to reach contact on the front side of a convoy,
  so the ends must not be thinned **[K]**.
- **Patrolling stations**: when escorts are too few, "holes" between them appear; escorts oscillate
  (for instance 500 yd each way) in an irregular pattern so a boat running submerged cannot rely on
  a known hole and the average screen strength, not the weakest point, applies **[K]**.
- **Pickets** (escorts stationed out ahead and on the flanks) add depth, watch visually and by radar for
  surfaced boats, and investigate contacts. Staggered line screens interfere with wakes and
  manoeuvring. Do not turn a convoy into unswept water; extend the screen toward the expected turn,
  since tracking boats accumulate along a flank on the surface and become dangerous when the
  convoy turns **[K]**.
- **Observed**: 16 escorts around a convoy perimeter of about 30 mi (a large North Atlantic convoy, night
  surfaced attacks, radar fitted but not all centimetre sets) each effectively covered about 2 mi of
  perimeter, i.e. an effective detection range of about **1 mile** against a surfaced night attacker;
  the loss curve against number of escorts showed no sign of flattening; the report suspects a
  large escort mass also discouraged U-boats from pressing home attacks **[O]**.
- Sonar sweep rate of a ship is only about 15 sq mi/h; five ships need about 6 days to search a
  100 mi square; a single aircraft covers the same for surfaced boats in 4 h **[O]**.

## 3. Aircraft in an aerial escort [K]

- Detection by an aircraft is by the inverse-cube law (`search-and-sighting-theory.md` §3); the
  screening diagrams are drawn with effective visibility E. Chance of sighting at lateral range 2E
  is about 2 %, so a track passing farther than 2E is ignored in the calculation.
- Aircraft visit each point of the escort pattern every T' hours; a boat moving at w knots covers
  w·T' miles between visits. If that exceeds the width of the band inside which sighting is
  possible (lateral range up to D = 2E), a boat gets at most one chance per pass, with
  probability proportional to the band width over w·T'; if less, it gets two or more chances.
  All boat headings are averaged **[K]**.
- The aim is defensive: success includes reducing the boat's chance to attack, not only sinking it.
  A flying pattern that keeps boats submerged beyond reach of the convoy counts as success **[K]**.

## 4. Barrier patrols [K][M]

- **Barrier**: a line patrol across a channel or strait that a submarine must pass. Aircraft
  fly out and back across the passage; the spacing between the legs, relative to the aircraft's
  effective visibility E, sets the chance of detection per passage: for parallel legs spaced S,
  P(S) = erf(0.954·E/S) with the inverse-cube law (see `search-and-sighting-theory.md`).
- Types: **stationary** (aircraft relative to the channel cover the same band), **advancing**
  (searcher faster than the target, barrier moves up the channel), symmetric crossover paths
  with lead angle a so that, relative to the moving target, the flight legs form regular lines.
  If the target's speed is overestimated, the legs cross more densely, so tightness rises but less
  than it would with the right speed.
- Worked example [K]: close a 600 mi channel to a surfaced submarine at 12 kn with a 90 % chance,
  aircraft at 130 kn, E = 20 mi. P = 0.9 needs S = 16.4 mi; the count of aircraft comes to 4, but
  with four the barrier would advance; flying them closer to be stationary gives S = 15.15 mi,
  92.5 % detection, upsweep length M = 55.5 mi, lead angle 5°18', patrol cycle about 10.1 h
  (needs a long-range PBM or PB4Y class aircraft). Alternative: 9 aircraft abreast 16 mi apart, one pass per
  day, about 91 %. The author notes E = 20 mi is too high for ships but about right for surfaced
  submarines.
- **Barrier versus a diving submarine** [M]: if the boat can run submerged only a distance a
  and cannot be detected underwater, the patrol must vary its position day to day, over a range
  wider than a, or the boat dives under the whole band. With the patrol at x with probability
  density φ(x), the boat surfaced with probability ψ(x) at x (∫ψ dx = a), detection chance
  G = ∫ P(x)·φ(x)·[1 − ψ(x)] dx. Safe tactic for the patrol: place the barrier with density
  inversely proportional to P(x) (spend more time where the aircraft detect worse), so the chance of
  contact is the same wherever the boat dives. For the boat: submerge in proportion that equalises
  its exposure, never making the boat's chance depend on where the barrier happens to be.
  Their game values are equal, which is the "safe" solution for both.
- **Special barriers**: MAD at the Gibraltar strait gave two sinkings in two months where thousands
  of hours of random MAD search in the open Atlantic had failed (MAD range about 100 yd); boats
  stopped trying the passage for over six months **[M]**. The Bay of Biscay patrols, in effect a
  transit barrier, are in `asw-operational-research.md` §8.

## 5. Quick rules distilled for simulation

- Aircraft detection of a surfaced boat falls to about 9 % at lateral range E and 2 % at 2E; escort
  line efficiency is W/S; a 16-escort night convoy screen was effectively one escort per 2 mi of
  perimeter. These are derived or reported figures; none are tuned guesses.
- Best-practice conditions for a barrier: surfaced boat, E known from visibility and altitude (see
  `visual-sighting-statistics.md` §3), detection law inverse cube; worst: boat submerged (aircraft eye
  and radar see only snorkel heads at 1/10-1/100 of the sweep) or in haze.

## Gaps and conflicts

- Screen line efficiencies of 15 % and 25 % and the 75 %/85 % numbers are the source's illustrative
  numbers for one hypothetical convoy, not measured values.
- The exact aerial-escort detection formulas are in figures and long equations badly garbled by OCR;
  only the stated principles and the 2 %-at-2E convention are used here.
- The barrier worked example uses the author's rounding; we did not recompute the T = 10.14 h cycle.
- No historical statistic on how many surfaced boats penetrated a particular escort screen was
  found in this run; the OEG escort-count figure and loss curve are the closest.
