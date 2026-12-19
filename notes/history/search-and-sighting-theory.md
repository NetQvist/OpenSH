# Search theory of the war: formulas and operational checks (history)

| | |
|-|-|
| **Status** | Historical reference; this closes the gap noted in `asw-operational-research.md` (Koopman and Morse-Kimball are now read). |
| **Provenance** | All accessed 2026-12-19, text and formulas restated in our own words and notation. **[K]** B. O. Koopman, "Search and Screening", US Navy Operations Evaluation Group (OEG) Report 56, 1946, full text `https://archive.org/details/searchscreening56koop` (scan OCR; some figures and tables are lost, and where a symbol was garbled the formula was re-derived and checked against the text's own worked numbers). **[M]** Morse and Kimball, "Methods of Operations Research", OEG Report 54 (NDRC summary-report edition, declassified 1960), `https://archive.org/details/methodsofoperati02mors` (chs 3, 5, 7). **[O]** OEG Report 51 "Antisubmarine Warfare in World War II", `https://archive.org/details/antisubmarinewar51ster`. **[V]** "Visual Search Techniques", symposium proceedings of the Armed Forces-NRC Vision Committee, 1960 (papers by OEG authors), `https://archive.org/details/DTIC_AD0234502`. Source strength: all of these are primary wartime/immediate post-war documents unless marked "derived" (our own algebra from their equations). |

Companion notes: eye, lookout and sighting-range figures in `visual-sighting-statistics.md`;
screens, barriers and convoy detection circles in `screens-and-barrier-patrols.md`; sweep-rate
tables and Biscay history in `asw-operational-research.md`.

## 1. Vocabulary

- **Contact problem**: what the sensor (eye, radar, sonar) can detect, expressed as a probability.
  **Track problem**: where searcher and target move (searches, barriers, hunts, screens) **[K]**.
- **Glimpse**: one look or one radar scan with detection chance g. **Instantaneous detection rate**
  γ: chance per unit time while looking continuously (the limit of many glimpses) **[K]**.
- **Lateral range** x: closest-approach distance of a straight relative track. **Lateral range
  curve** p(x): chance of detecting a target that passes at x **[K]**.
- **Sweep width** W: the area under the lateral range curve, W = ∫ p(x) dx over all x. Meaning: a
  searcher moving through a uniformly spread target field detects as many targets as if it
  caught everything within W/2 each side and nothing beyond **[K][M]**.
- **Sweep rate** Q = W × relative speed (square miles per hour). **Effective visibility** E: half
  the spacing of parallel sweeps at which the chance of detection is exactly 50 % **[K]**.
- **Definite range law**: detection certain inside range R, impossible outside; then W = 2R and,
  because a spacing of 2W leaves a 50 % chance, E = W (= 2R) **[K]**. Used for planning when
  conditions are too uncertain for anything finer.

## 2. Core formulas (own notation)

1. **Detection while the relative track is followed**: P = 1 − exp(−F), with F the sum over
   glimpses of −ln(1 − g_i) or, for continuous looking, the integral of γ along the track.
   The independence assumption is valid only when failures at earlier glimpses tell you
   nothing about the conditions (see §6) **[K]**.
2. **Mean pick-up time** with constant rate γ is 1/γ **[K]**.
3. **Sweep rate against stationary or uniformly moving targets**: detections per hour
   N₀ = ρ · w · W, where ρ = targets per square mile, w = relative speed **[K]**.
4. **Several independent observers** on one track (several lookouts, or several identical
   aircraft on one path): potentials add, so with inverse-cube sighting W grows as √n, not n **[K]**.
5. **Random search** (navigation errors make any long search effectively random): chance of
   finding a target known to lie somewhere in area A after track length L is
   P = 1 − exp(−W·L/A); only W of the sensor matters, not the detailed law. The source calls
   this conservative for real searches **[K]**.
6. **Two regions** (target in A₁ with probability p₁, A₂ with p₂, total track L): put track into
   the more rewarding region first; the optimum spreads effort so the marginal gain
   p_i·(W/A_i)·exp(−W·L_i/A_i) is equal. Counter-intuitive result: a very large effort should be
   spread *more* into the unfavourable period (night, bad area) than the favourable one,
   whereas modest effort should all go to the favourable one (day versus night with a radar
   that works both, eye only by day) **[K]**.
7. **Mean-free-path theorem** (same exponential law applied to a covered area a):
   P(hit) = 1 − e^(−θ) with θ = a/A; number of hits is Poisson with mean θ. Examples in the
   source: a ship that makes 2.5 Atlantic crossings before being sighted and is torpedoed in
   1 of 4 sightings has a mean free path of 10 crossings, so the chance of surviving n trips
   is e^(−n/10) **[M]**. (Survivorship by crossing: 1 trip 90 %, 5 trips 61 %, 10 trips 37 %;
   derived.)
8. **Operational sweep rate** from data: Q_op = (C/T) · (A/N), C contacts, T searcher-hours,
   A area searched, N estimated enemy units present (needed to within a factor of 3).
   **Theoretical sweep rate** Q_th = 2 · R · v with R the effective lateral range and v speed.
   The ratio Q_op/Q_th measures how well the force uses its sensor plus how well the enemy hides
   (diving, countermeasures); it can even exceed 1 if both sides crowd into the same place **[M]**.
   Sweep rates were quoted on a log scale in "hemibels" (half a decibel-step = a factor of
   about 3.16): 1 hemibel = ×3 **[M]**.

## 3. The inverse-cube sighting law

- **Origin**: a flat patch (a ship's wake, area A) seen from height h at slant range s subtends a
  solid angle A·h/s³; the chance per unit time of sighting is assumed proportional to that
  solid angle: γ = k·h/s³, s² = h² + r². For r ≫ h this is γ ≈ k·h/r³ **[K]**.
  The wake, not the hull, is what an aircraft sees first in almost every sighting **[K]**.
- **Lateral range curve** (observer flying a straight line at speed w): integrating γ along an
  infinite track gives F(x) = 2m/x² with m = k·h/w, so
  p(x) = 1 − exp(−2m/x²) **[K]** (algebra checked with the source's eq. 22-26).
- **Sweep width**: W = 2·√(2π·m) (derived); W grows as the square root of altitude and falls as
  the square root of relative speed **[K]**.
- **Link to effective visibility E**: the source solves P(2E) = ½ and finds
  m = 0.046·E² **[K]**; hence **W ≈ 1.08·E** (derived), and
  p(x) ≈ 1 − exp(−0.092·E²/x²). Evaluated for our reference (derived):

| x / E | 0.2 | 0.3 | 0.5 | 0.75 | 1.0 | 1.5 | 2.0 |
|-|-|-|-|-|-|-|-|
| p(x) | 0.90 | 0.64 | 0.31 | 0.15 | 0.088 | 0.040 | 0.023 |

  So a track passing at 2 E is sighted only about 2 % of the time; the source uses D = 2E as the
  cut-off beyond which detection can be neglected **[K]**.
- **Parallel sweeps** at spacing S: chance for a target placed at random between sweeps
  P(S) = erf(0.954·E/S) **[K]**. Derived values: S = E → 0.82; S = 2E → 0.50 (definition);
  S = 4E → 0.26; S = E/2 → 0.99.
- **Why it is only an approximation**: no haze term, no sun, no contrast variation; valid at
  good visibility; the source says it is not applicable with any considerable haze, though
  plan comparisons made with it were unlikely to be reversed by a finer law **[K]**. The finer
  treatment (visibility, contrast, wake area) is in `visual-sighting-statistics.md`.

## 4. Glimpse model of visual search

- The eye works in fixations of about 0.25 s; in a scanning cycle it dwells on one line of sight
  for about 1 s (several fixations) then jumps, often by up to 10° **[K]**. Laboratory
  forced-scan work gave an effective cycle time T of 0.25 s, but line-search experiments and
  the first good operational data (air-sea rescue observations, which fitted well) needed
  T ≈ 1.5-1.65 s, i.e. a loss of a factor of about 6 against ideal looking **[V]**.
- For a line scan the one-fixation chance g is proportional to the "threshold off-axis angle" θ₀
  of the target divided by the angle subtended by the scanned line (constant 2.36 for the line
  case); for an area scan g ∝ θ₀² over the solid angle scanned. Doubling the field to be
  covered halves the chance per look; using several lookouts with separate sectors, or being
  told the bearing (e.g. by radar), raises g directly **[K][V]**.
- Fitted constants: whole-aircraft-crew search for surfaced U-boats in the Bay of Biscay
  (529 sightings with reported ranges; mean aircraft speed 135 kn; altitude ratio to maximum range
  about 0.06) corresponds to roughly **one quarter of an ideal laboratory lookout** scanning the
  forward 180° **[K]**. Listed causes: dirty or scratched windows, fatigue, other duties,
  scanning off the best line, effort concentrated in the front 45-90° **[K]**.
- **Scanning rule from the maths**: if γ falls faster than r⁻² (inverse cube, exponential
  attenuation), a searcher who only wants maximum sweep width should look straight abeam (aircraft:
  all scanning at 90° to track, half each side). If the aim is to see the target *before it sees
  you* (surfaced U-boat that may dive) look ahead instead; the source recommends scanning the
  forward 180° along a line at the maximum-range distance **[K]**.

## 5. Operational checks from wartime data

### 5.1 US submarine patrols against merchant shipping [M]

| Region | Area (sq mi) | Ships present N | Ship flow/day | Sub-days | Contacts | Q_op (sq mi/day) | Share of flow sighted by a sub | Sightings per sub-day |
|-|-|-|-|-|-|-|-|-|
| B | 80,000 | 20 | 6 | 800 | 400 | about 2,000 | 0.08 | 0.5 |
| D | 250,000 | 20 | 3 | 250 | 140 | about 7,000 | 0.20 | 0.6 |
| E | 400,000 | 25 | 4 | 700 | 200 | about 4,500 | 0.07 | 0.3 |

- Theory: 200 mi/day patrol speed and 15-20 mi sighting range of a merchant ship give 6,000-8,000
  sq mi/day, matching D and E; so no important shipping was missed through poor lookouts, and the
  enemy was not evading effectively. Region B was low because heavy anti-submarine activity there
  kept the boats submerged longer **[M]**.
- Yield comparison: a boat spends about a third of its time in the patrol area (10 days a month),
  sweeping about 60,000 sq mi; one ship in eight sighted was sunk; at one merchant per 1,000 sq
  mi that is about 8 ships per month. A long-range aircraft flies about 80 h/month, half in the
  area, sweeping 500 sq mi/h on merchant ships (about 20,000 sq mi), sights 20 and sinks about one
  in 40 sighted: about 0.5 ship/month. One submarine was thus worth about a squadron **[M]**.

### 5.2 Aircraft against surfaced submarines [M]

- Planning figures: patrol aircraft 150 kn; visibility of a surfaced U-boat in flyable weather
  about 10 mi; so Q_th = 2 × 10 × 150 = 3,000 sq mi/h (7 hemibels).
- Three coastal regions, three consecutive months (hours in thousands, contacts, N estimated):

| Region | Month | Subs N | Plane-hours (000) | Contacts | Q_op (sq mi/h) |
|-|-|-|-|-|-|
| A (300,000 sq mi) | Apr / May / Jun | 7 / 7 / 6 | 20 / 25 / 24 | 39 / 37 / 30 | 80 / 60 / 60 |
| B (600,000) | Apr / May / Jun | 1 / 4 / 3 | 6 / 7 / 9 | 2 / 35 / 14 | 200 / 750 / 300 |
| C (900,000) | Apr / May / Jun | 3 / 7 / 5 | 5 / 5 / 6 | 4 / 11 / 9 | 240 / 280 / 270 |

- B and C were about one tenth of theory. Half of that gap (a factor of about 3) was the
  submarines' diving tactics (the May jump in B came from boats staying surfaced longer, then
  heavy attacks made them cautious again); the remaining factor of about 3 was poor lookout
  practice. Patrol is monotonous (hundreds of flying hours, about 6 months, between sightings)
  and without competitive practice exercises performance falls to under a third of the maximum;
  diverting 10 % of the effort into practice raised overall effectiveness 2-4 times **[M]**.
- Region A was a further factor of 3 low because flying was in the wrong place: 3/4 of the flying was
  within 60 mi of the coast, where boats kept submerged. Contacts per 1,000 flying hours by
  distance offshore **[M]**:

| Offshore band (mi) | 0-60 | 60-120 | 120-180 | 180-240 |
|-|-|-|-|-|
| Flying hours | 15,500 | 3,700 | 600 | 170 |
| Contacts | 21 | 11 | 5 | 2 |
| Per 1,000 h | 1.3 | 3 | 8 | 12 |

  Moving 2,000 h/month outward would have about doubled contacts; in practice, once flying was
  spread, the outer-zone yield fell to 4-5 per 1,000 h as boats grew wary (but still 3 times the
  inshore yield) **[M]**. Lesson used in design: more contacts near shore reflect more flying
  there, not more boats; yield per hour is the number to compare.
- Biscay (130,000 sq mi): Q_op about 300 sq mi/h in early 1942 and again early 1943; a factor of 5
  of the 10-fold gap to theory was the boats' habit of surfacing mostly at night while patrols flew by day,
  a factor of 2 attributed to lookout fatigue. After L-band radar receivers worked (late summer
  1942) Q_op fell to about a fifth; 10-cm radar from 1943 restored it by mid-summer; then the
  Germans cut the number of boats and kept them down in the Bay. The Biscay sighting percentages
  are in `asw-operational-research.md` **[M]**.
- Radar early-warning on US submarines: first set detected Japanese aircraft at 1.4 times the
  visual range; aircraft contacts per 100 patrol days with the radar on / off were 86 / 61 in area
  A and 67 / 51 in area B (ratios 1.4 and 1.3, matching the range ratio). So the radar did not
  attract aircraft; US boats were caught surfaced in under 5 % of Japanese air attacks, while
  Allied aircraft caught U-boats surfaced in about 50 % of their attacks **[M]**.
- Intermittent radar against a search receiver: with a good duty schedule the chance of
  approaching undetected to normal radar contact range could reach 70 %, at a small cost in
  radar sweep width; allied crews switched microwave radar off early, cutting effectiveness by a
  factor of 2-3 before the German receiver was really effective, and the Western Atlantic ratio of
  visual to radar sweep rate hardly changed until the end of the war **[M]**.

### 5.3 Where a sensor has almost no sweep: MAD [M]
- MAD range about 100 yd (aircraft at 250 ft over a boat at 250 ft), only 1/50-1/100 of radar's
  sweep rate: comparable to "a blind man drawing a pencil line through one dot on a large floor".
- It paid only as a barrier: a MAD patrol across the Straits of Gibraltar, laid out by search
  theory, got two sinking contacts in two months and a third soon after; no boat tried the passage
  for over six months. Radar was useless there as boats passed submerged **[M]**.

## 6. Testing sensors: how the numbers were obtained [M][K]

- **Direct trial**: fly distance L through area A with n targets placed at random, C contacts:
  W = C·A/(n·L). Very rarely used (randomness hard, edge effects, enormous flying) **[M]**.
- **Range-distribution method** (common): approach a target repeatedly, record first-detection
  range, build P(range). "Detection expectancy" φ(r) = −ln(1 − P); its slope shows bad spots.
  For a track at lateral range x, φ_x = ∫ f(√(x²+y²)) dy, p(x) = 1 − e^(−φ_x), W = ∫ p dx **[M]**.
- Trial values are optimistic compared with operations. Operational curves mix heterogeneous
  visibility, target size, set condition and operator skill; with unknown, slowly varying conditions
  the successive glimpses are *not* independent: if early glimpses failed, poor visibility becomes
  more likely and later chances are lower. Method: compute at fixed conditions, then average over the
  distribution of conditions. Example: if a fraction e of radar sets is in good adjustment, multiply
  the good-set curve by e **[K]**. Averaging a normal spread of definite ranges gives an
  effective visibility that differs from the mean range **[K]**.
- Observed first-contact distributions are wider than theory; operational sweep widths come out
  2-3 times below trial values after set drift (moisture in wave guides or radomes), odd propagation
  and operator performance **[K]**.

## 7. Radar detection model [K]

- Free-space echo power ∝ P_t·A²·σ/(λ²·r⁴): doubling maximum range needs 16 times the power.
  Near a calm sea with the target also near the sea, echo power follows r⁻⁸ instead (rough sea:
  in between). Radar horizon: R(nmi) = 1.25·(√h_radar + √h_target) with heights in feet (4/3-earth
  refraction); ducting under temperature or humidity inversions can give far longer ranges, and
  an echo recorded varying 53 dB (200,000 times) in 2.5 h.
- **Blip-scan ratio** ψ(r): fraction of scans that show a recognizable blip. *Class A* targets
  (large ships, beam-aspect surfaced submarines, many flat plates and corners) fluctuate pulse to
  pulse, so ψ rises from 0 to 1 over a short range band (near "definite range"). *Class B* targets
  (bow or stern aspect submarines, periscopes, snorkel heads: smooth curved) fluctuate scan to scan
  and ψ rises gently, so they are detected occasionally far out.
- Detection criterion: n consecutive blips (n = 2 or 3) with the operator watching the right place
  (probability p₀, often small through distraction, fatigue, or burial in sea clutter); then the
  per-scan glimpse chance is g(r) ≈ p₀ · ψⁿ. For Class A targets W is about twice the range where
  ψ = 0.1, almost independent of wind. For a 150-kn aircraft with 12 rpm scan, the target moves
  0.21 nmi between sweeps **[K]**.
- **Sea state**: for snorkel targets with APS-15A radar at 500 ft, sea state 1 allows search in any
  direction; in sea state 3 upwind search detects nothing and downwind search width collapses.
  Search for snorkel should be flown downwind when sea state exceeds 1; for larger targets wind
  direction matters little **[K]**.
- Radar versus eye are complementary: the eye is ragged at long range (1° fovea) but has a broad
  lobe of peripheral vision at short range, radar scans without gaps but has a minimum range
  (antenna pattern, antenna tilt and sea return, which grows with altitude and sea roughness) and
  blind spots inside the sea-return patch **[K]**.
- Snorkel: average radar detection range about 1/3 of a surfaced boat's; many snorkel echoes are too small
  until they enter sea clutter; German absorber coatings cut range to 15 % of the uncoated figure
  **[O]**.

## Gaps and conflicts

- Many figures in [K] and [M] sit in graphs and tables lost to OCR (sweep width versus
  altitude for radar, blip-scan curves, Table 1 of [K] ch. 4 only partly legible). Only values
  printed in the text are used. Garbled constants (the source prints "m = 0.046 E²" and
  "erf(0.954 E/S)") were cross-checked: they agree with the worked example (E = 20 mi, 90 %,
  S = 16.4 mi).
- Our W ≈ 1.08·E and the p(x) table are derived, not printed. The source states E = W only for the
  definite range law.
- [M] does not name the theatre or dates of the three aircraft regions A-C; the Biscay example is
  identified. Conversion "hemibel = ×3.16" is our reading of the unit.
- The 4 : 1 comparison of ideal lookout to aircraft crew, and the "factor 6" fixation time, come from
  different authors in [K] and [V]; they are consistent in spirit, not identical definitions.
- Not found: Fleet ASW Bulletin issues and Coastal Command Review texts (not online in this run), so
  no independent British sighting-range statistics beyond [K][M][O].
