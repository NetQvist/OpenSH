# Visual sighting at sea: eye, lookout and range statistics (history)

| | |
|-|-|
| **Status** | Historical reference; adds depth to `visibility.md` (read that first for the short list of lookout drills). |
| **Provenance** | All accessed 2026-12-19, own words. **[K]** Koopman, "Search and Screening", OEG Report 56 (1946), `https://archive.org/details/searchscreening56koop` ch. 4 "Visual Detection" and ch. 5 radar (scan OCR; tables partly lost). **[M]** Morse and Kimball, "Methods of Operations Research" (1946), `https://archive.org/details/methodsofoperati02mors`. **[O]** OEG Report 51 "Antisubmarine Warfare in World War II", `https://archive.org/details/antisubmarinewar51ster` (ch. 10 convoying, ch. 13 search; also `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-13.html`). **[V]** "Visual Search Techniques", proceedings of the Armed Forces-NRC Vision Committee symposium, 1960 (papers by OEG authors and by Mackworth), `https://archive.org/details/DTIC_AD0234502`. **[L]** US Navy "Lookout Manual" (NavPers 170069), `https://www.ibiblio.org/hyperwar/USN/ref/Lookouts/index.html`. **[U]** British "Interrogation of U-Boat Survivors, Cumulative Edition", `https://uboatarchive.net/British%20Reports/CumulativeEdition.htm` (read in three parts; chs II-IV, X, XI and appendix). Strength: all primary (wartime or immediate post-war), "derived" = our own arithmetic. |

## 1. How the eye was modelled (OEG 1946) [K]

- Day vision uses cones; the fovea is 1-2° across, cone spacing about 0.5 minute of arc. Away
  from the axis cones thin out and rods increase to a peak near 18°; so by day look straight at
  the spot, at night look about 6° off it.
- Eye movement: it jumps and sees only during fixations of about 0.25 s. At extreme range a small
  target is seen only on the fovea (visual axis within about 1°); closer in, targets are seen
  progressively further off-axis ("out of the corner of the eye").
- Adaptation: much quicker to brighter than to darker light; cones need several minutes to dark-
  adapt, rods about half an hour **[K]** (matching [L]: almost blind for some minutes, fairly good
  at 10 min, best at 30 min).
- Contrast, not colour, decides daylight sighting. Threshold contrast for 57 % one-look detection
  of a circular target falls with the target's visual angle α (minutes of arc): about
  1.6 % + 15/α² on the fovea (derived from the source's range formula; the printed Craik
  fit is 1.75·θ² plus a size term, θ = angle off axis in degrees, constant out to 0.8°)
  **[K]**. The one-look chance g is a function of C/C_t (apparent over threshold contrast); the
  57 % level defines the "detection lobe" that radar-style diagrams show.
- Shape: a long thin target (length/width 100) at just 4.5 square minutes of solid angle is seen at
  half the range of a disc of the same area. Contrast threshold rises about 3-4 times when the
  length/width ratio goes from 2 to 100-200 (worst near 10 square minutes). A wake is long and
  thin but near-isotropic enough that the effect is small; periscope and snorkel are far thinner
  **[K]**.
- Exposure: if the target position is already known, detection chance does not improve with
  exposure beyond one fixation (about 0.25 s); the time penalty comes from not knowing where to
  look **[K]**.

## 2. Atmosphere, sea and sun [K]

- Contrast falls with range as exp(−3.44·R/V), V = meteorological visibility, derived from a
  78 % intrinsic contrast of a dark object against the horizon sky and a 2.5 % operational
  threshold (laboratory threshold is often lower, but 2.5 % matched operational visibility
  estimates).
- Sea brightness: a perfectly calm sea mirrors the sky, 4 % of the sky's brightness looking
  straight down rising to 100 % at the horizon; but as soon as the sea is even mildly
  disturbed it is about **half** the sky brightness from the horizon down to 45° below it, and
  falls from about 50 % to 4 % between 45° and straight down. A mirror sea only matters within a
  few degrees of a low sun or moon; glassy sea or within about 10° of the sun upsets these rules
  (sun glare hides contrasts).
- A ship's wake or a submarine's wake is a good diffuse reflector with intrinsic contrast about
  **50 %** against sky-bright sea. Typical wake areas: surfaced U-boat about 13,000 ft² (photographs
  from the air gave 7,000-15,000, mean 11,000; the range-fit value was 13,000); destroyer, escort
  or medium merchant ship about 10⁵ ft²; large warship or fast liner about 2·10⁵ ft² (exponents
  inferred from the scan). A snorkelling boat at 6 kn leaves a wake of only about 2,000 ft², "several
  hundred times" the mast's own aspect area **[K][V]**.
- Maximum sighting range (target seen exactly at the foveal threshold) is fairly sharp as human
  measurements go: the source plots the one-glimpse chance against range/maximum range over roughly
  0.8-1.4 and calls the uncertainty "relatively small" **[K]**. Aircraft look at a flat wake
  obliquely, so its apparent area is the true area foreshortened in proportion to altitude over
  range (this is why sighting range depends on altitude and why the 600 ft per mile rule exists)
  **[K]**.
- Windows: soiled or scratched aircraft windows reduce apparent contrast and shorten both
  maximum range and the sighting angle **[K]**.

## 3. Aircraft sweep widths, naked eye [K][O][M]

| Altitude (ft) | Vis 3 mi, surfaced boat under way [O] | Vis 15 mi [O] |
|-|-|-|
| 500 | 3.0 | 8 |
| 1,000 | 3.5 | 10 |
| 2,000 | 3.5 | 11 |
| 5,000 | n/a | 12 |
| 10,000 | n/a | 14 |

(sweep width in nautical miles). Original OEG ch. 4 table (surfaced submarine or small merchant,
sweep width in mi, naked eye; scan columns partly illegible, values at meteorological visibility
1, 3, 5, 10, 15, 20, 30, 40, 50 mi) **[K]**: at 500 ft 0.9, 3.2, 4.3, 7.5, 8.6, 9.6, 11, 12, 13;
at 1,000 ft 0.9, 3.7, 5.3, 8.5, 11, 12, 14, 15, 16. Sweep width for larger ships at the same
visibility is far higher (medium ships and large combatants listed up to 7,000-10,000 ft).

- Doctrine: patrol no higher than 600 ft per nautical mile of maximum range, so the detection
  lobe still intersects the sea in a wide band; fly high enough to see the horizon; best scanning
  line is the sea at maximum range, usually 3-4° below the horizon, "two or three fingers" with the
  fist at arm's length **[K]**.
- Binoculars (7×50, US Navy standard; Mark 41 in the later study): a larger apparent target but
  field narrowed 7 times, so the lookout must scan a line seven times longer: per-lookout detection
  rate k falls to one seventh. Result: **binoculars are worse than the naked eye whenever
  meteorological visibility is under about 10 mi** for a surfaced boat's wake, and only help in
  scanned-length terms above about 20 mi visibility **[K][V]**.
- Snorkel wake seen from 3,000 ft, naked eye / 7×50 (visibility unlimited, 50 mi, 20 mi; derived
  from [V] tables, scan partly garbled): maximum range 10.5 / 8.5 / 7.0 mi unaided versus
  38.6 / 22.0 / 14.4 mi with binoculars; search area per glimpse 17.1 / 13.4 / 10.8 versus 16.2 / 6.1 / 2.3
  sq mi. Operational trials against a snorkelling US submarine (1,500-5,000 ft, visibility about
  15 mi) gave larger maximum ranges with binoculars but smaller sweep widths **[V]**.
- Sea and visibility effects seen in 1943 Biscay sightings: sightings per 100 sorties by
  meteorological visibility 0-4 / 5-12 / over 12 mi were **6.2 / 14 / 22** at patrol height up to
  2,000 ft and **7.9 / 26 / 37** above 2,000 ft **[O]**: high patrol helped little in haze and a
  lot in clear air.
- Surface craft searching visually for a surfaced boat: sweep rate about 0, because the U-boat
  sees the ship first and dives; visual search by escorts only holds boats down **[O]**.

## 4. Fatigue, vigilance and inattention

- Mackworth's clock test (RAF radar-watch research): a hand jumped 3.6° each second, 100 jumps
  per revolution; occasional double jumps were the "signals". In successive half-hour periods the
  share of signals **missed** was 16 %, 26 %, 27 % and 28 % **[V]**. Reproduced by more than 25
  investigators; the loss happens with no change in the sensory threshold, so it is a loss of
  attention, not eyesight **[V]**. (A search summary put the first-half-hour fall at 10-15 %; not
  verified.)
- Operational equivalents: an air crew performs at about one quarter of an ideal lookout [K]; unless
  practice is kept up lookout effectiveness drops below one third of its maximum, and 10 % of
  flying time spent on competitive practice improved results 2-4 times **[M]**.
- Rest rotation: change lookout stations frequently to relieve monotony **[K]**; U-boat lookouts
  were relieved from lookout in half-hour spells by taking the quartermaster's place to rest the
  eyes **[U]**.
- Night: fatigue degrades night vision; white light, even briefly, destroys dark adaptation
  (red light only); 30 min in red goggles then 5 more min in darkness at the station before
  relieving the watch **[L]**.
- Radar operators: n consecutive blips plus operator attention p₀; "inattentiveness" in
  operations may be very large and "the value of p₀ is frequently very small" **[K]**.

## 5. Sighting by lookouts (US Navy manual) [L]

- Naked eye on aircraft: about 6,000 yd; binoculars give two to three times that; step the glasses
  5° at a time, pause about 1 s per step; clear sky: 0-30° elevation with binoculars, rest eyes with
  naked eye above; low overcast: sweep binoculars to 3° elevation per 1,000 ft of cloud base (9-10°
  at 3,000 ft), naked eye to 50°; overcast at 2,000 ft limits binocular use to below about 6°.
- Night search: eyes about 10° above or below the horizon, jumps of 10-15°; on very dark nights
  looking straight at the horizon leaves the area in front unseen; movement is easier to pick up
  than a stationary object; ships show up against a rising or setting moon, coastal lights, or as
  dark breaks in moon or star glitter; phosphorescent bow wave and wake can give a ship away.
- Submarine spotting: periscope only a few inches out in calm sea, raised mostly at slow speed,
  typically 10 s at a time; a periscope going downwind or lee may show no feather; oil slicks
  break up quickly in a moderate sea; at night the foam of an awash boat may show more than
  the conning tower; a boat awash is a very small target; a torpedo (up to 50 kn) can run
  more than 100 yd ahead of its visible wake, so a lookout has only seconds.
- Failures of the instrument: binoculars left in sun or sudden temperature change, fogging in
  freezing weather, misaligned barrels, wrong eyepiece/interpupillary setting, sun glare
  (use goggles or filters), variable-density goggles set too dark reduce range.

## 6. U-boat lookouts [U]

- Watches: seamen stood three 4-hour watches; cruising bridge watch: the officer of the watch
  covers 90° left of ahead round to dead ahead, one seaman covers from 90° right to astern; the
  petty officer covers dead ahead to 90° right, one seaman 90° left to astern. In the Bay of Biscay
  two men on the 20 mm guns also watched the quarters and two extra aircraft lookouts stood on
  the upper platform (one each beam, one astern).
- Optics: 7× day glasses; night glasses under 7×; brown anti-dazzle glasses for officers and
  lookouts. Rotor kite on some larger boats to about 400 ft raised the range of vision to 20-25 mi
  but was only for empty waters; a 48 ft lookout mast with crow's nest fitted in 1943 could not be
  used above sea state of Force 3.
- Dive times from the alarm to periscope depth (13 m): about 30 s (500-t), 40 s (740-t), 45 s
  (1,200-t), 60 s (1,600-t); the bridge is out of sight in about 20 s; descent 0.5-0.8 m/s; extra
  gun platforms lengthen the time; removing a radar-warning aerial adds seconds.
- Sea state: with seas of about 4 m crests the boat could keep an efficient lookout heading into the sea
  at about 5 kn; in heavy seas lookout from the bridge is "extremely difficult". In flat calm the bridge
  is comfortable and "a U-boat should see aircraft before being sighted itself".
- Attack practice: convoys usually first sighted at 10-15 mi (see `visibility.md`); boats favoured dawn
  and dusk for sharp silhouettes against a light horizon, attacked down-sun to avoid periscope
  glint, and downwind in bad weather to close fast and avoid spray on the optics.
- Aircraft: until mid-1942 boats relied wholly on lookouts to detect aircraft; radar-warning
  receivers from about August 1942; boats dived on sight of any aircraft (about 120 ft) until spring
  1943, then stayed on the surface by day and fought. A 20 mm gun could not cover a blind
  arc of 18° each side of the bow at heights under 50 ft; gunners held fire to about 1,000 yd.
- Watch periscope (1.5× or 6×) searches the sky up to the vertical but was used as little as
  possible and never with aircraft suspected; attack periscope only 40° above the horizon.
- Comparison: hydrophone ranges in good Atlantic conditions: destroyer or small merchantman up to
  10 mi, convoy up to 20 mi, halved or worse in poor sound conditions. Gema radar (calibrated to
  10 mi) really gave at most about 5 mi on surface targets and 10 mi on aircraft at 1,500 ft.

## 7. Convoys, smoke and horizon [O][K]

- Masts and superstructure are seen at about the same range for a convoy as for a single ship;
  a large convoy raises sweep rate only about 50 %. Smoke is visible up to about 40 mi. If each
  ship smokes a fraction b of the time, the average sighting range on an n-ship convoy is
  R = R₂ − (1−b)ⁿ·(R₂ − R₁) with R₁ the range on the ship, R₂ the range on smoke. Using
  R₁ = 4 mi, R₂ = 24 mi, b = 0.10: 1 ship 6 mi, 8-ship convoy 11 mi, 64-ship convoy 23 mi **[O]**.
  (With 50+ ships the convoy is effectively always smoking.)
- Radar on convoys: US submarines saw about 35 % longer range on 3-4 ships than on one;
  aircraft radar on large Atlantic convoys only 10-25 % more than on a single ship **[O]**.
- Optical horizon (standard geometry, derived): d(mi) ≈ 1.17·√h(ft). A 5 m bridge eye (16 ft)
  sees the sea out to 4.7 mi; a 25 m mast top (82 ft) is visible from that eye out to 4.7 + 10.6 =
  about 15 mi, in line with the 10-15 mi convoy sighting reports. Radar horizon uses the factor 1.25
  and the sum of √heights in feet **[K]**.
- Visual search for non-smoking convoys in ideal weather is limited by curvature and refraction
  alone; haze can cut it drastically, smoke increases it **[K]**. The convoy detection circle
  radius for a surfaced U-boat in most cases was 15-30 mi **[K]**.

## 8. Conditions in which sighting failed (summary)

| Condition | Effect | Source |
|-|-|-|
| Haze, visibility ≤ 5 mi | Aircraft sweep width 3-4 mi instead of 8-14; sightings per 100 sorties 6-8 instead of 22-37 | [O] |
| Binoculars, visibility < 10 mi | Worse than naked eye (smaller field, 7 times longer scan) | [K][V] |
| Sun within about 10°, glassy sea, low moon | Sea contrast rules break down; glare hides targets | [K][L] |
| Snorkel or periscope in sea state | Wake tiny (2,000 ft² at 6 kn); periscope leeward leaves no feather | [V][L] |
| Prolonged watch | 16 % missed first half hour, 26-28 % later; one third of maximum without practice | [V][M] |
| Dirty windows, effort bunched ahead | Crew about 1/4 of ideal lookout | [K] |
| Dark, night | Rods need 30 min; any white light spoils it; eye more sensitive to movement | [K][L] |
| Inshore flying | 1.3 contacts per 1,000 h at 0-60 mi from shore vs 12 at 180-240 mi | [M] |
| Heavy sea (U-boat bridge) | Lookout "extremely difficult" above moderate sea; mast unusable above Force 3 | [U] |
| Surface ship searching by eye for surfaced boat | Sweep about 0: boat sees ship first | [O] |

## Gaps and conflicts

- The original OEG tables of sweep width for medium and large ships and the maximum-range
  graphs (Figures 5, 6, 11) were not readable in the scan; only two submarine rows of Table 1 are
  quoted, with columns mapped by count (nine visibilities); treat as approximate.
- Wake-area exponents for medium and large ships are inferred (printed values illegible).
- Our "1.6 % + 15/α²" foveal threshold is derived from the printed range formula
  R₀ = 0.164·√((C₀−1.57)·A) (A in ft², R₀ in nmi): the printed Craik fit is partly garbled.
- The "aircraft sighted first versus U-boat sighted first" statistic was not found in a
  primary document. The nearest figures are the US-submarine case (surface captured in under 5 %
  of Japanese attacks, about 50 % for Allied aircraft against U-boats) quoted in
  `search-and-sighting-theory.md` and the U-boat report's remark about flat calm. No night sighting range
  of a trimmed-down U-boat by an escort lookout (versus radar) was found; the OEG report only says
  radar was needed to find boats "outside visibility distance" at night and that boats closed
  to about 600 yd for firing.
- Mackworth's detection percentages are from a secondary quotation in [V] of his 1950 data; the 1948
  paper itself was not retrieved.
- A Scripps thesis (1962, 3,465 aircraft sighting reports of surface vessels) exists but its scanned
  text could not be read; no figures from it are used.
