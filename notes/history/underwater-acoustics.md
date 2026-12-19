# Underwater acoustics I: sea water, layers, transmission and echo range (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Scope** | How the sea shaped echo ranging and listening in 1939-45: sound speed, thermal layers, the afternoon effect, bathythermograph, shadow zones, transmission loss, echo range. Noise, reverberation, wakes, ship noise and cavitation are in `underwater-acoustics-noise.md`. Weapons and escort practice: `asw.md`, `convoy-escort-practice.md`. |
| **Provenance** | All accessed 2026-12-19, text in our own words. **[P]** NDRC Div. 6 Summary Technical Report vol. 8 "Physics of Sound in the Sea" (1946, US Navy reprint), `https://archive.org/stream/physicsofsoundin00rese/physicsofsoundin00rese_djvu.txt` (US wartime measurements, mostly 24 kc echo ranging, off San Diego and in the Atlantic). **[U]** NDRC Div. 6 vol. 7 "Principles and Applications of Underwater Sound" (1946), `https://archive.org/stream/principlesapplic07unit/principlesapplic07unit_djvu.txt`. **[O]** OEG Report 51 "Antisubmarine Warfare in World War II", ch. 11, `https://www.ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-11.html`. **[B]** BdU Current Order No. 23, Aug 1944, `https://www.uboatarchive.net/BDU/BDUOrder23.htm`. **[W]** WHOI Oceanus "How WHOI helped win World War II", `https://www.whoi.edu/oceanus/feature/how-whoi-helped-win-world-war-ii`. **[H]** DOSITS "Between World War I and World War II", `https://dosits.org/people-and-sound/history-of-underwater-acoustics/between-world-war-i-and-world-war-ii-the-1920s-and-1930s`. **[K]** Wikipedia "Bathythermograph", `https://en.wikipedia.org/wiki/Bathythermograph`. **[M]** Wikipedia "Speed of sound" (Mackenzie equation), `https://en.wikipedia.org/wiki/Speed_of_sound`. **[N]** uboat.net "Counter sonar measures - a bathythermograph", `https://uboat.net/articles/45.html`. **[J]** RCN asdic history page, `https://jproc.ca/sari/asd_et2.html`. **[C]** Costoya et al. 2014 Bay of Biscay mixed layer (modern), `https://pmc.ncbi.nlm.nih.gov/articles/PMC4055712/`. **[X]** our own arithmetic on the cited numbers (marked "calc"). Units: the wartime reports use feet, yards, kilocycles (kc = kHz), deg F and dB re 1 dyne/cm2; metric and deg C added by us. Text of [P] and [U] was read from OCR and some table cells are damaged (noted where it matters). |

## 1. Sound speed in sea water

- Reference value used by the wartime reports: 4,742.4 ft/s (1,445 m/s) at 32 deg F (0 deg C),
  1 atm, 35 g/kg salinity **[U]**. The modern Mackenzie equation gives about 1,449 m/s for the
  same state (calc from **[M]**); the 4 m/s gap is the older reports' constants.
- Temperature dominates: about 4.7 m/s per deg C near 0 deg C (8.5 ft/s per deg F), falling to
  about 2.2 m/s per deg C near 32 deg C (4.0 ft/s per deg F at 90 deg F) **[P]**. A 10 deg F
  (5.6 deg C) drop lowers speed by about 1 % **[P]**.
- Salinity: +1 part per thousand gives +4.27 ft/s (+1.3 m/s) **[U]**; negligible except near
  river mouths (a surface layer of fresh water over salt water can make a stable surface sound
  channel there) **[U]**.
- Pressure (depth): +1.82 ft/s per 100 ft, i.e. +0.0182 m/s per m **[U]** (Mackenzie:
  +0.0163 m/s per m **[M]**). Only visible where temperature is constant, e.g. a mixed layer
  gives a slightly rising speed with depth **[U]**.
- Mackenzie, T in deg C, S in ppt, z in m: `c = 1448.96 + 4.591T - 0.05304T^2 + 0.0002374T^3
  + 1.340(S-35) + 0.0163z + 1.675e-7 z^2 - 0.01025T(S-35) - 7.139e-13 T z^3` (check: 25 deg C,
  35 ppt, 1000 m gives 1550.74 m/s; error about 0.07 m/s) **[M]**.
- Calc from the formula at S = 35, z = 0: 0 deg C 1,449; 10 deg C 1,490; 20 deg C 1,521;
  30 deg C 1,545 m/s **[X]**. Salinity slope at 10 deg C about 1.24 m/s per ppt **[X]**.
- Deep structure: temperature falls with depth to about 2,500 ft (760 m), so speed falls; below
  that pressure wins and speed rises, leaving a permanent speed minimum (deep sound channel)
  **[U]**. Sound under about 200 c in that channel was heard over thousands of miles **[P]**, but
  no wartime sonar used it **[P]**.
- Refraction rule: rays bend toward lower speed, i.e. in practice toward colder water
  **[P][U]**.

## 2. Thermal structure of the upper ocean

### 2.1 What a bathythermogram shows

- About 90 % of all bathythermograph records worldwide show an isothermal (mixed) surface layer
  over a sharp thermocline **[U]**.
- In an isothermal layer the speed still rises slightly with depth (pressure), so rays curve
  upward and are trapped against the surface; below the layer the thermocline bends them down
  **[U]**.
- The result is the "split beam": a limiting ray, horizontal at the depth of maximum speed,
  separates sound that stays in the layer from sound that dives into the thermocline **[U]**.
  Theory predicted an empty shadow below it; measurement showed no sharp drop (surface
  reflections and the rounded corner of the profile leak sound in), only a faster decay below
  the split **[U][P]**.
- Reference depth code: D2 = the depth at which the temperature is first 0.3 deg F below the
  surface value, the smallest difference a wartime BT could establish with certainty **[U]**.
  The US sorted all echo-ranging results by D2 (section 5).
- Pattern names used in the US reports: CHARLIE (weak surface gradient, about 0.5 deg F in the
  top 30 ft), NAN (stronger), MIKE, and PETER (positive gradient, temperature rising with
  depth, which gave good, deep-water-like transmission even in shallow water) **[P]**.

### 2.2 Mixed layer depth by season and place

Wartime figures are open-ocean US Pacific examples; regional modern figures are labelled.

| Place / season | Mixed layer depth | Source |
|-|-|-|
| 40 N 170 W, March | more than 450 ft (140 m) | **[U]** |
| same, May | about 150 ft (45 m) with a small thermocline; day-heating gradient at the surface | **[U]** |
| same, July-Sept | warmer, sharper thermocline, deepening through summer | **[U]** |
| same, January | thermocline below 400 ft (120 m) | **[U]** |
| Below about 600-700 ft (180-215 m) | surface processes rarely reach; permanent thermocline | **[U]** |
| Tidal seas such as the English Channel | stay mixed through the year (strong tidal stirring) | **[U]** |
| Bay of Biscay, winter (modern data) | mean maximum winter mixed layer about 140 m (south-east corner) to 270 m (north) | **[C]** |
| Bay of Biscay, summer | shallow, no value in the source we read | **[C]** |
| Summer, all temperate seas (general) | two thermoclines: a shallow one at about 15-20 m and a deeper one near 150 m | **[N]** |

- Latitude: the annual cycle is strongest between 40 and 50 degrees; low latitudes change
  little through the year **[U]**. Coastal and low-wind areas with equatorward flow (California)
  have even stronger summer surface gradients **[U]**.
- Upwelling coasts (west coasts, eastern equatorial oceans) can have a shallow or absent
  thermocline; the centres of the subtropical gyres a very deep one **[U]**.
- Mediterranean: modern oceanography reports a shallow summer sound channel there; no wartime
  Mediterranean echo-range data was found (see Gaps).
- Arctic and Barents routes: surface water near 0-4 deg C is uniformly cold, so the sound speed
  rises with depth and refracts sound toward the surface (surface duct), the reverse of
  summer temperate conditions; this is from a modern DOSITS Arctic noise page
  (`https://dosits.org/science/sounds-in-the-sea/noise-field-in-the-arctic`, seen only as a
  search snippet), not wartime data (see
  `underwater-acoustics-noise.md` for ice noise).

### 2.3 Daily cycle and the afternoon effect

- Discovery: in 1937 echo ranging from a US ship got worse each afternoon, sometimes no
  echoes at all; the cause was solar heating of the top few metres by 1-2 deg C, which made a
  steep surface gradient and a shadow zone just under the surface layer **[H][W]**.
- Pattern: strong negative surface gradients peak about 1600 and are weakest about 0600;
  commoner in summer **[U]**.
- Wind kills it: gradients develop with wind force 3 or less and are rare above force 4
  **[U]**. With force 4+ turbulence prevented stability in the critical layer (WHOI 1942 report
  as summarised in its library record, not read in full) **[A]**.
- Cloud: heavy cloud cuts incoming solar radiation to under 25 % of a clear day's **[U]**.
- Heating is shallow: over 50 % of the sun's energy is absorbed in the first few inches and
  only about 3 % reaches 300 ft **[U]**.
- Geography: most frequent in high latitudes in the open ocean, rarer near the equator
  (trade-wind belts stir the surface), but "notorious" off Southern California **[U]**.
- Frequency of occurrence: about 20 % of the time on average (1942 WHOI summary, via its
  library abstract) **[A]**.
- Night: cooling produces convective overturn, so the layer is isothermal again by morning; a
  tiny positive gradient may show at 0600 and be gone by 0800 **[U]**.
- Size of the effect: surface-gradient transmission worsens by 40 dB or more, see 4.2.
- Hunter's rule: after a calm sunny morning expect poor ranges, shorten ping interval and
  close up spacing **[P]**; hunted's rule: ride just below the surface gradient in the
  afternoon (see 3.3).

## 3. Shadow zones and the layer effect

### 3.1 Surface gradient shadow (afternoon effect)

- If the temperature falls by about 1 deg F or more in the top 30 ft the beam bends down
  strongly; a shallow hydrophone or target beyond a limiting range lies in a shadow zone
  **[P]**. An example: 1.4 degrees limiting-ray angle, shadow beyond about 500 yd (455 m)
  from a projector at 16 ft **[U]**.
- Inside the shadow the level falls steeply: about 50 dB per kyd at 25 kc (about a third of
  that at 5 kc) **[P]**; a 30-40 dB drop near the limiting range is typical **[U]**.
- Only scattered sound reaches far into the shadow, at about 50 dB anomaly with 100 ms pings,
  and that scattered sound is proportional to ping length **[P]**.
- A shallow target is therefore hidden when the beam passes under it: "at 1,000 yd a shallow
  target is missed if the drop is 1 deg F or more in the top 80 ft" **[P]**.
- A deeper hydrophone (50-100 ft) hears better than a shallow one in these conditions, since
  the beam sinks toward it (except at ranges under about 400 yd, where the shallow one is
  better) **[U]**.

### 3.2 The layer effect below a deeper thermocline

- Definition: a drop in maximum echo range when the submarine dives below the thermocline.
- British trials: in 40 of 68 runs the maximum range fell as the submarine went from
  periscope depth to about 100 ft; of the 28 runs with no layer effect almost all had very weak
  gradients and 3 of the other 5 were in shallow water **[P]**.
- In the 12 runs where the temperature above and below differed by more than 9 deg F, the range
  on the deep boat was 20-90 % of the periscope-depth range, average 65 % **[P]**.
- US trial (USS Semmes against four fleet boats): isothermal layer 150 ft thick over a sharp
  thermocline; below 250 ft keel depth the echo range was consistently about half the
  periscope-depth range **[P]**.
- Rule of thumb from the same sources: a sharp gradient at depth can cut the range on a deep
  boat to "much less" than on a periscope-depth boat, so the range on another escort says
  nothing about the range on a deep U-boat **[P]**.
- The reports give a formula for the extra loss below the layer: anomaly = 5 log(...) built
  from the speed change over the top 30 ft of the thermocline, the surface-layer speed and the
  projector's height above the layer, plus the normal absorption term; accurate out to about
  4,000 yd at 24 kc **[P]**.
- Sound conditions and results (US surface attacks, OEG 51): good or fair sound, 120
  incidents, 27 % damaged; poor or bad sound, 74 incidents, 5-7 % damaged **[O]**.

### 3.3 How the hunted used it

- US submarines: BT mounted on the hull; commanders sought a thermocline to evade surface
  sonar and depth charges **[K]**. The BT became standard on US submarines and A/S ships
  **[H]**.
- WHOI's Lt. Mary Sears compiled BT data into "Submarine Supplements to the Sailing
  Directions" so commanders could find the layers in advance **[W]**.
- German instruction: BdU Current Order 23 (August 1944) told commanders to measure water
  density (density layers shifting against each other), watch the signal strength of the
  enemy's sonar when hunted and go into a layer unfavourable to sound; change depth up or down
  if hydrophone reception is poor **[B]**. No depths or numbers are given in it **[B]**.
- Practical depths: a submarine sitting at the 15-20 m layer on a calm summer afternoon could
  evade a hull sonar and still be shallow enough to observe and fire; seeking it needed a
  towed or variable-depth sonar lowered below the layer **[N]**.
- Escort side: the BT told the sonar officer the maximum range on a boat at evasive depth, for
  spacing escorts and for deciding whether to detach ships from a convoy; when ranges were
  short ships had to be spaced closer **[P]**.
- A U-boat could not take BT readings while submerged; it only had its own depth's speed
  indirectly **[N]**.

## 4. Transmission loss

### 4.1 Spreading and absorption

- Transmission loss H = S (source level) - L (level at range). Anomaly A = H - 20 log r
  (r in yd); positive A = worse than inverse square **[P]**.
- Absorption term: A = a x r/1000, a in dB per kyd **[P]**.
- Average attenuation coefficient a in sea water, dB per kyd (reading of a damaged table; first
  three cells inferred from the surviving sequence) **[P]**:

| Frequency (kc) | 20 | 24 | 30 | 40 | 50 | 60 | 80 | 100 | 500 | 1000 |
|-|-|-|-|-|-|-|-|-|-|-|
| a (dB/kyd) | 3 | 4 | 6 | 10 | 13 | 18 | 26 | 35 | 150 | 300 |

- 24 kc isothermal average: 4.4 dB per kyd (half of the individual runs differed by more than
  1 dB from it) **[P]**; at 24 kc the measured value is about 100 times the theory from viscosity,
  above 1 Mc it is 3-4 times theory **[P]**.
- Difference 60 kc minus 24 kc: about 8.5-9 dB per kyd **[P]**.
- Low sonic frequencies: a is under about 1 dB/kyd below 2 kc and below about 0.005 dB/kyd at
  about 2 kc in the deep channel (upper limit) **[P]**; if it were 0.1 dB/kyd near the surface,
  fast warships would be heard hundreds of miles away, which they were not **[P]**.
- Surface-layer day-to-day variation of a at 24 kc: probable error of one run to 6,000 yd about
  +/-0.5 dB/kyd; the true coefficient varies by place and time **[P]**.
- Surface reflection (image interference) at sonic frequencies: effective surface reflection
  coefficient 0.8 at 200 c, 0.7 at 600 c, 0.5 at 1,800 c, mostly gone above 2 kc **[P]**.

### 4.2 Typical anomalies, 24 kc, surface projector, shallow hydrophone

| Condition | Result | Source |
|-|-|-|
| Isothermal 40 ft or more (D2 over 40 ft) | anomaly roughly linear with range out to 10,000-15,000 yd | **[U]** |
| Strong surface gradient (D2 under 20 ft) | anomaly curves down and flattens near 40 dB | **[U]** |
| Below a thermocline, deep target | reduced; at depth anomaly decreases somewhat again | **[P]** |
| Worst versus best conditions at 3,000 yd, near surface | received energy can differ by a factor of 1,000,000 (60 dB) | **[P]** |
| Transmission run-to-run variation (no BT change, 20 min apart) | average 4 dB | **[P]** |
| Fluctuation of a shallow-projector signal | 40 % average variance (interquartile spread 20 %) | **[P]** |
| Fluctuation, deep projector, direct path | 5-10 % | **[P]** |
| Short-time change | 20 % change in about 0.5 s at under a few hundred yd, about 2 s at several kyd in the direct field, about 0.02 s in a shadow | **[P]** |

- Surface sound channel (temperature fall near the surface over 100 ft of isothermal water):
  rare and short-lived; about 25 of many hundreds of San Diego runs showed 10 dB or more peaks,
  some 20-25 dB at 4,500-6,000 yd **[P]**.
- 60 kc behaves differently: no systematic effect of D2 in the 20-160 ft range, and the
  difference to 24 kc grows by 15-20 dB per kyd in some thermocline cases **[P]**.

### 4.3 Shallow water

- "Shallow" means bottom-reflected sound is not much weaker than direct; over the continental
  shelf (under 100 fathoms, 180 m) it is shallow for most uses; deep ocean is always "deep" for
  narrow supersonic beams, but not necessarily for sonic listening at long range **[P]**.
- Sonic frequencies: loss follows about an inverse 1.5 power of range plus an absorption that
  rises about linearly with frequency up to about 20 kc **[P]**; mud bottoms reflect poorly;
  other bottoms about equally **[P]**.
- 24 kc, wind force 0-2: anomaly rises 5 dB/kyd over stony or sand bottom, 6 dB/kyd over rock;
  add about 1 dB/kyd at wind force 3 **[P]**. Over a sloping bottom with a negative gradient it
  can exceed 10 dB/kyd; in 5 fathoms of water over sand 16 dB/kyd **[P]**.
- Isothermal shallow water is at least as good as deep isothermal water; soft mud and strong
  positive gradients (PETER) make shallow water behave like deep water **[P]**.
- Bottom-reflected sound dominates beyond a few thousand yards at sonic frequencies, with a
  loss of 80-85 dB roughly constant out to 10,000-20,000 yd in 1,000 fathoms; a listener whose
  available signal is under 80 dB is limited to under 2,000 yd, one over 80 dB may suddenly hear
  10,000-20,000 yd **[U]**.
- In shallow water the tilted Q-beam of the British 144Q struck the bottom and returned long
  drawn-out echoes like heavy reverberation; the effect vanished in deep water **[J]**.

## 5. Echo ranging against a submarine

### 5.1 Example calculation (24 kc, horizontal beam, 1945 US estimates) [U]

- Inputs: source 110 dB, directivity index -23 dB, submarine target strength 5 / 15 / 25 dB,
  noise-limited case, the "available signal" is 128 / 163 / 198 dB (unfavourable / average /
  favourable). Typical values within +/-10 dB of about 160 dB **[U]**.
- With pure inverse-square loss (no anomaly) the ranges would be 1,600 / 10,000 / 90,000 yd;
  these are far above what happened because real anomalies are large **[U]**.
- With measured anomalies, estimated maximum echo range by thermal class (yd; D2 classes: 1 = 0-5 ft,
  2 = 5-20, 3 = 20-40, 4 = 40-80, 5 = 80-300 ft) **[U]**:

| Class | D2 | Unfavourable | Average | Favourable |
|-|-|-|-|-|
| 1 | 0-5 ft | 350 | 600 | 1,200 |
| 2 | 5-20 ft | 500 | 1,050 | 2,000 |
| 3 | 20-40 ft | 650 | 1,800 | 2,800 |
| 4 | 40-80 ft | (damaged cell) | 2,200 | 5,500 |
| 5 | 80-300 ft | 1,200 | 3,100 | 6,500 |

  (in metres, the average column is about 550 / 960 / 1,650 / 2,010 / 2,830 m; calc **[X]**.)
- When reverberation, not noise, limits the range, the averages drop further: classes 1-3 give
  about 400 / 800 / 1,400 yd (unfavourable 300 / 550 / 900, favourable 500 / 1,000 / 2,000) **[U]**.
- Compare the one-line figures in `asw.md`: contact lost at 275 m, search at about 1,350 m
  average from a destroyer in a general account **[N]**; the tables above show why: the
  average afternoon boat under a strong surface gradient was out of reach beyond 550-960 m.
- Fast own ship: asdic echoes are very hard to hear above about 15 kt because water flow past
  the dome masks them; dome limits 20-25 kt **[J]**.
- Set specifics: British 144Q selectable range 1,000-2,500 yd, the Q-beam added to keep deep
  contacts at short range **[J]**.

### 5.2 Submarine as a target

- Target strength at 24 kc: beam aspect about 24-26 dB (+/-4-5), bow about 13 dB (+/-6),
  stern 12-19 dB (+/-5) for fleet-type boats; S class beam 20-25 dB, R class stern 4-8 dB
  **[P]**. Optical-model estimates gave 25 dB beam, 5-9 dB bow/stern for several US boats
  **[P]**.
- Aspect matters: a beam target gives about 10-12 dB more echo than a bow or stern target
  (calc **[X]**), the scatter between runs 3-6 dB **[P]**.
- Depth and speed: no significant difference between 1-3 kt and 6 kt; at 6 kt a
  periscope-depth fleet boat left a wake that produced strong echoes several hundred yards
  behind it **[P]**.
- Operational attack results (OEG 51): average range of contact loss by US ships rose from
  176 yd (Jul-Dec 1942) to 279 yd (Mar 1944-May 1945) as boats dived deeper **[O]**; single ship
  regained contact with probability 0.54-0.68, coordinated groups 0.8-0.9 **[O]**; coordinated
  attacks produced 2-3 times as many successes **[O]**.

## 6. Summary: conditions that made the hunter blind

| Condition | Effect (24 kc) | Who benefits |
|-|-|-|
| Calm sunny afternoon, wind under force 3, summer, mid-latitude | 40 dB shadow zone; echo range on a shallow boat 550-960 m | hunted |
| Boat 100-250 ft below a strong thermocline | range 20-90 % (average 65 %) and as low as about 50 % | hunted |
| Wind force 4+, overcast, or night cooling | isothermal; ranges 2,000-3,000 m or more | hunter |
| Tidal or heavily mixed seas | no layer to hide under | hunter |
| Shallow water over mud or sand, wind force 3+ | 5-16 dB/kyd; reverberation and bottom echoes | hunted |
| Escort speed over 15 kt | self-noise and flow mask echoes | hunted |
| Strong positive gradient or surface channel (rare) | occasional 20-40 dB bonus peaks | hunter, unpredictable |

## Gaps and conflicts

- Several table cells in the OCR text of [P]/[U] are damaged: the first three entries of the
  attenuation table (reconstructed as 3, 4, 6 dB/kyd at 20, 24, 30 kc) and the class-4
  unfavourable range (printed "100", certainly a misprint); the reverberation-limited averages
  for classes 4-5 are lost.
- The reference sound speed (1,445 m/s at 0 deg C) differs from the modern formula (1,449 m/s);
  we give both.
- Pressure coefficient 0.0182 (1945) versus 0.0163 m/s per m (Mackenzie).
- The "20 % of the time" frequency of the afternoon effect and the wind-force 4 threshold come
  from a library abstract (the full report returned an access error), so treat them as
  second-hand.
- No wartime Mediterranean, Biscay or Arctic echo-range statistics were found; regional layer
  depths for Biscay are modern climatology. Mid-ocean Atlantic winter mixed layer depth was not
  found as a number (the Pacific 40 N example is the nearest wartime figure).
- The US data is mostly San Diego and east-coast measurements at 24 kc, with a US-style
  projector at 16 ft; British asdic at 14-22 kHz and escorts with a deeper dome will differ.
- Mary Sears's supplement and BT counts per ship class: no figures found.
