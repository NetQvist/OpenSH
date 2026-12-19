# Underwater acoustics II: noise, reverberation, wakes and listening (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Scope** | Reverberation, wake echoes and bubble screens, ambient noise by sea state, rain, biological noise and false contacts, ship and submarine radiated noise and cavitation, passive listening ranges, ice. Sound speed, layers, transmission loss and echo range are in `underwater-acoustics.md`. |
| **Provenance** | All accessed 2026-12-19, text in our own words. **[P]** NDRC Div. 6 vol. 8 "Physics of Sound in the Sea", `https://archive.org/stream/physicsofsoundin00rese/physicsofsoundin00rese_djvu.txt` (reverberation chs 11-17, wakes chs 26-35). **[U]** NDRC Div. 6 vol. 7 "Principles and Applications of Underwater Sound", `https://archive.org/stream/principlesapplic07unit/principlesapplic07unit_djvu.txt` (chs 12-15: ship sounds, background noise, listening). **[O]** OEG Report 51 ch. 11, `https://www.ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-11.html`. **[G]** Wikipedia "Gruppenhorchgeraet", `https://en.wikipedia.org/wiki/Gruppenhorchger%C3%A4t`. **[S]** uboat.net "Underwater sound detector in WW1 and WW2" (Derencin, 2003), `https://uboat.net/articles/id/52`. **[R]** U-353 interrogation report, `https://www.uboatarchive.net/Int/U-353INT.htm`. **[D]** DOSITS "What are common underwater sounds", `https://dosits.org/science/sounds-in-the-sea/what-are-common-underwater-sounds/`. **[W]** WHOI Oceanus "Eavesdropping on shrimp's snap chat" and related pages seen as search snippets (`https://www.whoi.edu/oceanus/feature/snap-chat-eavesdropping-on-snapping-shrimp-communication/`). **[T]** TIME "Science: Pig-Boats and Whales", `https://content.time.com/time/magazine/article/0,9171,933901,00.html` (first lines only). **[F]** warhistory.org "Allied countermeasures against the snorkel-equipped U-boat II", `https://warhistory.org/article/allied-countermeasures-against-the-snorkel-equipped-u-boat-ii`. **[I]** DOSITS "Noise field in the Arctic" (modern), `https://dosits.org/science/sounds-in-the-sea/noise-field-in-the-arctic`. **[SFV]** `sensor-figures-verified.md` in this folder (Bauer's 1996 GHG paper, `https://www.cdvandt.org/GHG1996.pdf`, secondary; accessed 2026-12-19). **[X]** our arithmetic on cited numbers ("calc"). Levels: dB re 1 dyne/cm2 (= 1 microbar = 100 dB re 1 micropascal) unless stated; "kc" = kHz; 1 yd = 0.914 m. OCR damage in [P]/[U] is noted where it affects a figure. |

## 1. Reverberation (what swamped the echo)

- Definition: the quavering ring heard after each ping, caused by many small scatterers; it is
  proportional to ping length and masks echoes **[P]**. In echo ranging it is "likely the most
  important factor" in the unwanted background **[U]**.
- Three types: volume, surface, bottom **[P]**. Past about 1,500 yd in deep water what is heard
  is nearly always volume reverberation; at shorter range, surface reverberation can exceed it
  in high sea states with a horizontal beam **[P]**.
- Range laws (24 kc): volume reverberation falls with the square of range (20 dB per decade),
  surface reverberation with the cube at low wind speed, and the fifth to seventh power above
  20 mph wind **[P]**. Real levels fall faster still when the beam is bent down.
- Volume scattering coefficient: 10 log m between -50 and -80 dB, typically -60 dB at 24 kc,
  rising about as the first power of frequency between 10 and 80 kc **[P]**.
- Deep scattering layer (probably biological): a projector aimed down saw reverberation
  fall to a range of 600-700 ft, then jump and stay high for about 700 ft of depth; scattering
  there was 15 dB or more above other depths; some layers persisted a month or more off San
  Diego **[P]**. A sonar's false bottom or phantom echo can result **[P]**.
- Surface scattering vs wind (horizontal beams, 100 yd range): median 10 log m' = -57 dB for
  wind up to 8 mph, -22 dB over 20 mph, a 35 dB rise; at 1,500 yd or more reverberation no
  longer depends on wind **[P]**.
- Level spread: horizontal-beam 24 kc levels vary from highest to lowest by tens of dB for a
  given range and wind, so no exact prediction was possible **[P]**.
- Bottom reverberation dominates in shallow water once the beam has reached the bottom; a rock
  or shell bottom (and snapping-shrimp grounds) are the strongest scatterers, smooth sand or
  mud scatter little **[P][U]**.
- Reverberation-limited echo ranges (average case, thermal classes 1-3): 400, 800, 1,400 yd,
  shorter than the noise-limited 600, 1,050, 1,800 yd (`underwater-acoustics.md` section 5)
  **[U]**.
- Ping length is the operator's lever: reverberation level scales with it **[P]**; keying
  interval doctrine is in `underwater-acoustics.md`.

## 2. Wakes and bubble screens

### 2.1 Geometry

- Acoustic wake depth of a surface ship about twice its draft, nearly constant out to 1,000
  yd astern **[P]**.
- Destroyer and escort wakes: beyond 100 yd astern the edges include a total angle of 1
  degree; nearer than that the width depends on speed: width w* at distance r* (yd): 16 kt 21/18;
  20 kt 39/33; 25 kt 75/64; 33 kt 93/80; farther astern width = w* + 0.017 (r - r*) **[P]**.
- Calc: a 20 kt escort's wake is about 41 yd wide at 500 yd astern **[X]**.
- Surfaced submarine wake: depth about 30 ft at 100 yd astern, 20 ft at 1,000 yd **[P]**.
- Submerged submarine at 6 kt at periscope depth: the wake reaches the surface by 100 yd
  astern (about 5 degree vertical half-angle) and reflects strongly **[P]**.
- Wake age: a wake is acoustically visible 20-40 minutes in good conditions; strength is
  constant for 2-5 minutes, then falls 1-2 dB per minute **[P]**. Consistent with the diffusion
  time of 0.1 cm-radius air bubbles **[P]**.
- Wakes are also thermal wakes; the temperature disturbance may persist **[P]**.

### 2.2 Blocking sonar

- Sound crossing a fresh destroyer wake (under about 500 yd astern, 20 kc): about 1 dB per
  yard horizontally; about 3 dB per yard for a vertical path up and down the middle (surface
  reflection) **[P]**. Calc: crossing a 33-40 yd wake costs roughly 30-40 dB, enough to hide
  anything behind it **[X]**.
- Attenuation increases with frequency and ship speed and falls with wake age (the report
  gives a formula with a decay of about 3 dB per minute) **[P]**.
- A projector lying inside a wake can lose output as well as hearing **[P]**.
- Propeller sounds heard directly behind a ship with a hydrophone at 10-20 ft depth show a
  loss of 10-100 dB per kyd at 5-60 kc **[P]**.
- Air content in the wake of a destroyer at 15 kt one minute after passage is of the order of
  10^-6 of the water volume (exponent badly OCR-damaged) **[P]**.

### 2.3 Wake echoes

- A wake returns an echo as a target. For long pings, an "opaque" wake 10 yd deep has a
  wake strength of -16 dB at 24 kc; the reflection coefficient parameter falls from -21 dB at
  1 kc to -28 dB at 45 kc **[P]**.
- A submerged submarine at 45-90 ft depth and 6 kt has a wake strength of about -30 dB, far
  below a surface ship's; a surfaced submarine's is about the same as a large surface ship's
  **[P]**.
- Practical effect: echoes from the destroyer's own wake gave false contacts; with the beam
  crossing a submarine from bow to stern the echo grew, fell to nothing, then strong echoes
  continued several hundred yards behind it (the wake) **[P]**.
- "Pillenwerfer"-type bubble screens (the German decoy) are mentioned as effective sonar targets
  and studied in chs 26-35 **[P]**; see `asw.md`/`uboat-equipment.md` for the device itself.

## 3. Ambient noise

### 3.1 Sea noise by state

- Source: mostly breaking wave crests; unbroken swell makes little noise **[U]**.
- Overall level (0.1-10 kc): deep sea about -5 to +6 dB, near the surface or in shallow water
  -17 to +9 dB (which range belongs to which row is read from a damaged table) **[U]**. Sea state 2 overall 0 dB **[U]**.
- Spectrum slope about -5 dB per octave regardless of sea state **[U]**; deep-sea noise
  almost isotropic and independent of depth, but near the surface fluctuates more **[U]**.
- Supersonic spectrum levels (at 24 kc, a 1-cycle band): -78 to -53 dB depending on sea state
  **[U]**.
- Knudsen curves (1948 report from the same programme): spectrum level in the band
  1-50 kHz depends on wind speed; slope -5 to -6 dB per octave **[D]**. I did not read the original table. A secondary paper's approximation, as quoted in a
  search snippet, gives roughly 44 dB (sea state 0) to 68 dB (state 5) re 1 micropascal squared
  per Hz at 1 kHz, with a 30 log (state + 1) rise **[X]**; treat as unverified.
- Surf: overall level 4 dB near the bottom 300 yd offshore in rough weather, like deep-sea
  sea state 4 and wind force 4-5 **[U]**.
- Self-noise and ambient at once: any listening set is limited by whichever is higher (ambient
  at a quiet station, own-ship noise from a moving ship) **[U]**.
- Ambient noise, 20-500 Hz: dominated by distant shipping, 1-30 kHz by wind/waves; above 100 kHz
  thermal noise **[D]**.

### 3.2 Rain, hail, traffic

- Rain: a rise of about 20 dB in overall noise during a heavy but not torrential rain at
  New London; hail likewise; no quantitative wartime data **[U]**. Modern: heavy rain up to
  35 dB across several hundred Hz to 20 kHz **[D]**.
- Harbour and approach traffic: overall 16 dB inside New York harbour, 6 dB in its approaches
  (Long Island Sound near lanes 8-10 dB lower than the harbour), versus 0 dB for sea state 2;
  10-18 dB above sea-state-2 noise at sonic frequencies **[U]**. Harbour listening was "extremely
  difficult" so detection hydrophones were set off the harbour entrance **[U]**.

### 3.3 Biological noise and false contacts

| Source | Where / when | Level and band | Source |
|-|-|-|-|
| Snapping shrimp | tropics and subtropics, rock/shell/coral bottoms under 30 fathoms; few on mud or sand | 1.5-45 kc, mainly 1.5-20 kc; spectrum level at 10 kc -39 to -29 dB; overall 5 to 7.5 dB; unchanging through the year; 2-6 dB higher at night; peaks about 1 h before sunrise and after sunset | **[U]** |
| Croakers, drumfish | Atlantic coast (Chesapeake season May-July), evening chorus lasting hours after sunset | below 1 kc, overall up to 36 dB; masks ship sounds completely | **[U]** |
| "Evening noise" (peanut-whistle sound) | Oahu, Midway; sunset to midnight | about 3 kc, about 15 dB above background, up to 8.5 dB overall | **[U]** |
| Porpoises, sea lions, seals, crabs, lobsters, groupers | various | clicks, squeaks, groans; overall up to 40 dB (porpoise) | **[U]** |

- Shrimp noise covers the frequency of supersonic listening and echo ranging: ambient
  spectrum levels of -49 to -39 dB instead of -78 to -53 dB **[U]**. Over a shrimp bed the
  hydrophone output is independent of direction and depth; at the edge it depends strongly on
  bearing **[U]**. A single snap reaches 189 dB (peak to peak, at 1 m, re 1 micropascal) **[D]**.
- Wartime: early in the war ordinary noise was replaced by a "frying fat" sizzle near tropical
  shores; the Navy had it studied, put recordings on a training record for sonar operators and
  mapped where it occurred **[U][W]**. A 1940s TIME piece (search snippet) says the shrimp were not where
  U-boats mostly cruised but were off Japan (single-source claim; see Gaps).
- Fish, whales and shoals as false contacts: a submarine's own echo ranging could return echoes
  from whales or shoals of fish **[T]**; a surface ship in 1944 treated several contacts in the
  Channel as fish and missed U-984 **[F]**. The 1935 hydrographic report in the same literature
  tells of a dense fish shoal under a hull producing a false echo that dispersed when the
  propeller backed (background, pre-war; search snippet only).
- False contacts in the US data: 24 % (370 of 1,518) of ahead-thrown practice attacks on
  "tame" submarines hit a false target **[O]**.
- Operator fatigue and judgement: in the U-379 case the hydrophone operator reported
  propeller sounds, the captain dismissed it and the boat was sunk by an escort; in the U-353
  case the escort's noise rose gradually among other sounds until it was 50 yd away **[R]**.

### 3.4 Ice noise

- Wartime: the NDRC studies list icebergs as detectable by echo ranging but give no measured
  strengths **[P]**.
- No wartime ice-noise figure found. Modern Arctic work: pack-ice noise comes from thermal
  cracking and pressure-ridge deformation, with persistent peaks near 15 Hz (always present) and
  300 Hz (during cooling); under calm, ice-covered conditions the water can be very quiet
  **[I]**. Winter monthly levels in the 200 and 800 Hz bands ran 20 dB above background in one
  modern study (search snippet) **[I]**. Whether ice noise mattered to 14-30 kc wartime sets is
  not known (see Gaps).

## 4. Radiated noise of ships and submarines

### 4.1 Submarines (US trials)

- Overall source level (0.1-10 kc, dB re 1 dyne/cm2 at 1 yd): from about 40 dB when creeping
  evasively to over 75 dB at top speed; averages 72 dB at 6 kt submerged or 12 kt surfaced and
  77 dB at top surface speed **[U]**.
- Boat-to-boat spread: 10-15 dB for identical conditions **[U]**.
- Cavitation threshold: one boat at periscope depth showed a source level rising 30 dB in the
  2 kt step from 4 to 6 kt; beyond 6 kt the curve flattens **[U]**. At 24 kc self-noise at the
  stern rose over 30 dB as speed went from 4 to 7.6 kt, cavitation starting near 6 kt **[U]**.
- Depth scaling: cavitation speed is proportional to the square root of total head
  h = 33 + depth (ft); the steep rise sits between V/sqrt(h) = 0.4 and 0.6 (V in kt, h in
  ft) **[U]**. Calc of the onset band: at 60 ft (periscope) 3.9-5.8 kt; 100 ft 4.6-6.9 kt;
  200 ft 6.1-9.2 kt; 300 ft 7.3-10.9 kt **[X]**. So going deep lets a boat run roughly twice as
  fast for the same noise.
- Newer designs cavitate at higher speed; US efforts cut radiated noise about 20 dB on average;
  some boats still showed reduction-gear tones below 1 kc **[U]**.
- Spectrum: falls about 6 dB per octave, so level at 100 c is about 20 dB above that at 1 kc;
  the peak shifts to lower frequency as speed rises, to higher frequency with depth **[U]**.
- Surfaced: diesels are the main source, electric drive about 20 dB quieter; below 3-4 kt at
  periscope depth the engine room dominates, above it the propeller **[U]**.
- Isolated noises: dropping a spanner or using the engine-room telegraph gave 45-50 dB, as
  loud as an evasive boat **[U]**.
- Directional pattern: nearly uniform, a 2-4 dB dip 10-20 degrees off the bow at 200 yd
  **[U]**.
- Narrow-band tones (propeller singing, gears) can be 35 dB above the rest and were heard 30
  miles away, although they added nothing to the overall level: a wide-band meter missed what
  a trained ear caught **[U]**.

### 4.2 Surface ships

- Overall source level: about 50 dB for launches and small craft at low speed to 110 dB for a
  battleship at 20 kt, equal to a sonar projector **[U]**.
- Empirical spectrum level at 5 kc, 1 yd: S = 60 log K + 9 log T - 25 (K speed in kt, T
  displacement in tons, ships over 400 tons); an error of a factor 2 in T changes S by under 3 dB
  **[U]**. Calc: a 10,000 t ship at 8 kt gives 65 dB, at 12 kt 76 dB; doubling the speed adds
  18 dB **[X]**.
- Spectrum falls 7 dB per octave (individual ships 5.5-8.6) in an average of 52 ships of 12 types
  **[U]**.
- Source mix: at 8 kt a large destroyer's engine room dominates, equal to the screws at about
  12 kt, screws dominate at 16 kt; Liberty ships were about equal at all speeds **[U]**.
- Ahead and astern of large ships the level 400-500 ft out is 5-10 dB below the beam level
  (hull and wake shadow) **[U]**.
- Time pattern: propeller beats at shaft or blade rate (3 or 4 per revolution) were the best
  recognition cue; rhythms are counted most easily at 2-3 beats per second and become a flutter
  above 15-20 per second **[U]**. Irregular transmission fluctuation can blur the rhythm at long
  range **[U]**.
- Critical speed: surface ships too show a sudden rise in noise once cavitation sets in, after
  machinery noise has dominated at low speed **[U]**.

## 5. Passive listening

- US supersonic listening: directivity index -23 dB (like an echo transducer); recognition
  differential about zero because supersonic noise has no tone, so the signal must be heard as
  rhythm at about 3 dB above the average level **[U]**.
- Sonic listening range depends on the available signal: under 60-80 dB the range is under
  1,000 yd (rarely more than 2,000 yd); over 80 dB the bottom-reflected path (loss 80-85 dB
  almost independent of range) opens ranges of 10,000-20,000 yd; reported US sonic listening
  ranges in excess of 15,000 yd under low self-noise and a loud target **[U]**.
- Self-noise masks listening on surface ships; most listening was done from submarines or
  stopped ships; a moving escort's passive receiver is limited to short ranges **[U]**.
- Japanese listening-only attacks on US submarines (July 1943-March 1944): 99 % no serious
  damage, 1 % major, 0 % sunk; echo-ranging attacks: 87 % / 12 % / 1 % **[O]**.
- German GHG (U-boat): 48 hydrophones in two groups of 24; filters at 1, 3, 6 kHz; range about
  20 km on single ships and 100 km on convoys (**unsourced**: Bauer's 1996 paper does not support
  it, and his 20-25 nm is a WWI-era figure **[SFV]**); 2 x 140 degree arc, dead 40 degrees fore and aft;
  bearing resolution under 1 degree at 6 kHz up to 8 degrees unfiltered; best used below 20 m at
  under 3 kt, unusable while cruising and not good at periscope depth **[G]**.
- Alternative German-range summary (sub at 4 kt): destroyer 5-10 nm, cargo ship 3.5-7.5 nm,
  convoy up to 50 nm; usable to 6 kt; at 15 kt only a few hundred metres; accuracy 2-3
  degrees **[S]**. Note the two sources' convoy ranges differ (100 km is 54 nm).
- Escorts were hard to bear on: in the U-172 case a destroyer's noise was too dense to get a
  bearing until it was almost overhead; in the U-353 case it was heard clearly only at about
  50 yd **[R]** (U-172 report seen as a search snippet).
- Surface-ship GHG (Typ 57): typical range 4-6 km, best case 40 km **[G]**.

## 6. Hunters, hunted and the numbers

| Condition | Effect | Number | Source |
|-|-|-|-|
| Submarine below 4-6 kt at periscope depth | stays below cavitation onset | +30 dB step above 4 kt | **[U]** |
| Submarine dives to 200-300 ft | cavitation threshold goes up | to about 6-11 kt | **[X]** |
| Escort above 15 kt | asdic and passive both masked | echoes "very difficult" | **[J]** |
| Escort wake, first 500 yd astern | blocks sonar astern | about 1 dB/yd, 30-40 dB across | **[P][X]** |
| Wind 20 mph and above | surface reverberation up 35 dB at 100 yd | 10 log m' -57 to -22 dB | **[P]** |
| Rain | masks passive listening | +20 dB overall | **[U]** |
| Shrimp ground | masks supersonic and sonic | ambient -49 to -39 vs -78 to -53 dB | **[U]** |
| Calm smooth sea (thermal layering) | worse sound conditions, better U-boat survival | 20 % damaged in calm seas vs 1 % in rough (US, Jul 1942-Jul 1943; samples of 16 and 13 incidents) | **[O]** |
| Poor or bad sound conditions | far fewer damaging attacks | 5-7 % vs 22-27 % | **[O]** |

## Gaps and conflicts

- No Atlantic-theatre wartime numbers for reverberation, ice noise or rain noise; the US data is
  San Diego, New London and Pacific shrimp grounds.
- The Knudsen sea-state values at 1 kHz are an approximation from a secondary source (an arXiv
  paper quoting Urick), not the original 1948 table; the NDRC volume's figure with dB-by-state
  curves could not be read from the OCR text.
- GHG convoy range: 100 km **[G]** vs "up to 50 nm" (93 km) **[S]**; both derive from German
  descriptions, neither primary; the verification pass found Bauer's paper gives no support
  for the 20/100 km claim (the suspicion that they are not primary is confirmed) **[SFV]**. A prisoner's remark that a contact keeper held a convoy at up to
  20 miles was seen only in a search summary and could not be located in the report text; it is
  not used above.
- Shrimp not occurring where U-boats mostly operated is from a 1940s popular press piece
  and is a single-source claim.
- The wake attenuation law (1.5 (v f)^? - 3.0 t) and the air content exponent are OCR-damaged;
  only the stated figures (1 dB/yd, 3 dB/yd, 1-2 dB/min) are used.
- The U-boat's own noise figures (as opposed to US boats) were not found; US submarine numbers
  are used as the order of magnitude. Type VIIC propeller or cavitation data is not in
  the sources read; see `submarine-hydrodynamics.md` for the physics-based estimate.
- "Whales as false contacts" rests on the opening lines of a magazine piece and an escort
  account; no wartime statistics on non-submarine contacts were found.
