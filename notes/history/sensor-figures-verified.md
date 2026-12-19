# Sensor figures: verification pass and new primary data (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19; own words, each fact tagged. Strength marks: **P** = read in a primary or near-primary document (wartime report, official technical history, author's own paper from archives); **S** = secondary history or encyclopedia; **U** = unverified (summary or lead only). **[N14]** NDRC Division 6 Summary Technical Report vol. 14, *Underwater Sound Equipment 1: Listening Systems* (1946), `https://archive.org/details/DTIC_AD0221591`. **[N15]** same series vol. 15, *Echo-Ranging Systems*, `https://archive.org/details/DTIC_AD0221592`. **[N16]** vol. 16, *Scanning Sonar Systems*, `https://archive.org/details/DTIC_AD0214253`. **[N1]** vol. 1, *A Survey of Subsurface Warfare in WWII*, `https://archive.org/details/DTIC_AD0221607`. **[OEG]** OEG Report 51 full text, `https://archive.org/details/antisubmarinewar51ster`. **[BG]** A. O. Bauer, "Some hardly known aspects of the GHG" (1996 paper), `https://www.cdvandt.org/GHG1996.pdf`. **[BH]** A. O. Bauer, "HF/DF, an Allied weapon against German U-boats 1939-1945" (1998 paper), `https://www.cdvandt.org/HFDF1998.pdf`. **[U570]** U-boat Archive, U-570 British report and interrogation report, `https://uboatarchive.net/U-570/U-570BritishReport.htm`, `.../U-570INT.htm`. **[A14]** NSA Battle-of-the-Atlantic HF/DF study, Appendix 14, `https://ibiblio.org/hyperwar/ETO/Ultra/SRH-BA-Appendix/Appendix-14.html`. **[RRP]** Canadian naval radio research paper on WWII operations, `http://jproc.ca/rrp/rrp3/nro_ww2.html`. **[NH]** naval-history.net HF/DF technical note, `https://naval-history.net/xGM-Tech-HFDF.htm`. **[JS1]** RCN asdic/sonar history pages, `https://jproc.ca/sari/asd_et2.html` and `https://jproc.ca/haida/asdic_sonar_sys.html`. **[JR]** FEAF Operations Analysis, *A Short Survey of Japanese Radar* vols I-III (Nov 1945), `https://archive.org/details/DTIC_AD0895891` (and `..892`, `..893`). **[ON9]** US Navy ORD-ONI 9 Rev. 2, Japanese naval matériel (data to 1 Dec 1944), `https://ibiblio.org/hyperwar/USN/ref/ORD-ONI-9/index.html`. **[WDR]** US Navy "Japanese anti-submarine warfare" report WDR58 section III, `https://www.ibiblio.org/hyperwar/USN/rep/WDR/WDR58/WDR58-3.html`. **[RB]** US Navy radar operator's reference, COMINCH P-08-03, `https://ibiblio.org/hyperwar/USN/ref/RADONEA/COMINCH-P-08-03.html`. **[RAF]** *The Royal Air Force 1939-1945* vol. II ch. 6 (official history), `https://www.ibiblio.org/hyperwar/UN/UK/UK-RAF-II/UK-RAF-II-6.html`. **[LL]** Wikipedia "Leigh Light", `https://en.wikipedia.org/wiki/Leigh_Light`; uboat.net "Leigh Light", `https://uboat.net/allies/technical/leigh_light.htm`. Earlier notes: `uboat-sensors-in-service.md`, `asdic-performance.md`, `asdic-statistics.md`, `radar-and-hfdf-performance.md`, `underwater-acoustics.md`, `underwater-acoustics-noise.md`. |

How to use: section 1 is the order of the work (the biggest gap, GHG ranges, was **not** closed
by any primary source); sections 2-9 are new figures; section 10 lists what this pass confirms or
contradicts in the older notes.

## 1. German passive listening (GHG, KDB, Balkon)

- Hardware as found in U-570 (captured Aug 1941, studied 1941-42): 24 Rochelle-salt hydrophone
  units per side (48 total) in a semicircle round the forward hydroplane, each with a one-valve
  head amplifier into an electrical compensator; selectable high-pass filters at 500, 1,000,
  3,000, 6,000 and 10,000 c/s; the British thought 48 receivers and a 10 kc/s filter unusually
  large **[U570] P**. Moving-coil phones; a rectifier stage could be switched in at the high
  filters **[U570] P**.
- Bearing sharpness against the filter chosen (British tests of the captured GHG, May 1942, as
  reported by Bauer): 6 kc/s filter about +/-1 degree; 3 kc/s about +/-1.5 degrees; 1 kc/s about
  +/-4 degrees; no filter (down to 500 c/s) about +/-8 degrees **[BG] S** (Bauer quotes the
  trial, not the report number).
- Why the filters matter: a merchant ship at 12-13 kn has its sound peak near 100 c/s and only
  about 10 % of its spectrum around 4 kc/s; a destroyer at 15 kn peaks near 200 c/s but still has
  about 30 % of its spectrum between 4 and 8 kc/s. So a high-pass filter gives sharp bearings on
  a destroyer but may lose a merchant ship altogether, and more gain was needed to make up the
  level **[BG] S**.
- Own-noise limit: the GHG was usable only at very slow speed; electric boats reduced to under
  3 kn, and a boat on snorkel had to stop the diesels completely; a boat at periscope depth was
  too close to the noisy surface layer and had to go to about 20 m (no periscope use)
  **[BG] S**.
- Balkon (Balcony): group of hydrophones in a new hull piece before the keel, tested in U-194,
  Feb 1943; sat about 2.5 m lower than the old GHG array; Bauer states about +70 % interception
  range versus the old GHG (from a figure in his paper); aperture tilted upward (about 60 degrees
  from horizontal according to Rössler, Bauer doubts it); blind sector aft between 150 and 210
  degrees **[BG] S**. No absolute Balkon range is given.
- The listening-room trick: the compensator could select the port or starboard group by hand,
  and the two groups were best used as independent halves so that sound from both sides at once
  could be told apart **[BG] S**.
- Absolute ranges: **no wartime measured GHG range against a single ship or convoy was found**.
  Bauer's only absolute figure is for the First World War era (amplified hydrophones, ships
  heard to 20-25 nautical miles = 37-46 km) **[BG] S**; it is not a WWII GHG figure. The 20 km
  (single ship) and 100 km (convoy) values repeated on hobby sites remain unsourced. Treat 20-25 nm
  as the "extreme, good-conditions" ceiling for a slow boat in calm water and plan for
  much less in sea state 4+.
- US comparison (NDRC, same technology class, supersonic and sonic arrays): the best US
  figure for a listening submarine **drifting in a No. 1 sea** over shallow water and hard bottom
  hearing a 4-kn periscope-depth submarine: 6,000 yd on the sonic array, 5,000 yd on the
  supersonic array; the same boat **underway at 6 kn**: 1,500 yd sonic, 2,500 yd supersonic
  (own-speed noise cut the range to 1/4 for the sonic array) **[N14] P**. Through-hull US
  submarine gear (JT/WCA types) heard a moderately noisy submarine at high speed beyond 6,000 yd
  with bearings within +/-2 degrees, working in moderately rough seas and up to 3-4 kn under
  sail **[N14] P**; over-side (lowered) gear gave 3,000 yd or more with +/-2.5 degrees in calm seas
  but failed in rough water because the shaft would not stay vertical **[N14] P**. An extreme
  listening range of 42,000 yd (21 nm, 38 km) on a battleship was verified; with split-
  hydrophone methods bearing accuracy better than 0.25 degree was demonstrated **[N14] P**;
  surface-ship propellers were heard beyond 20,000 yd on JP gear in very favourable
  conditions, destroyer auxiliary machinery to about 1,000 yd **[N14] P**.
- Listening by a ship with the engines running: US scanning sonar test (QH Model 2, March 1945): at
  15-20 kn a submarine's propeller noise was detectable at 7,800 yd although it gave no
  indication on the PPI **[N16] P**.

## 2. HF/DF bearing and fix accuracy

- Bearing error with the ship's own antenna (FH 4, the standard British set): a ship's
  superstructure re-radiates and bends bearings. Bauer gives the picture by frequency: 2 MHz
  small error; 4 MHz "quite some" error; 6 MHz aft bearings hardly possible; 10 MHz accurate
  bearings hardly possible; 16 MHz errors above 20 degrees **[BH] S**. The target for calibrated
  sets was 3-5 degrees **[BH] S**.
- Calibration: a vessel circled the ship at about 1 mile, a bearing every 5 degrees (71 steps per
  circle); port and starboard curves for each frequency; a sample correction of -6 degrees (green
  side) and -5 degrees (red side) at one reading. Theoretically over 500 curves for a
  3.7-15 MHz band at 20 kc/s steps, but the Admiralty listed only 44 frequencies for Atlantic and
  Arctic (ADM 220/69, 3 Jul 1943) **[BH] S**.
- Late 1943 Canadian finding: sea bearings and shore bearings on 4,000 kc/s differed by a constant
  reversal (reciprocal), seen in four escorts, so calibration was repeated often; calibration
  bearings were taken at intervals not over 5 degrees **[RRP] S**.
- Range of usefulness: ground-wave bearings (15-20 miles) were the ones a Senior Officer sent an
  escort down; FH 3/FH 4 ground-wave usable to 12-14 miles **[RRP] S, [NH] S**. Operator needs:
  85 % copy accuracy at 18 words per minute **[RRP] S**.
- Fix accuracy against known U-boat positions (Apr 1943-Apr 1945, Admiralty plotting centre
  data): average miss 109.4 mi, median 82 mi; grade bands A within 25 mi, N 26-50, V 51-75, L
  76-100, U1 101-150, U2 over 151; 76 % of transmissions gave a position usable for a fix; the
  watch officer's grade was right about 25 % of the time and right-or-better about 85 %; after the
  Feb 1944 review procedure, 21 % of fixes were revised and 80 % of those revisions were an
  improvement **[A14] P**. (Bearing errors in degrees are not tabulated in the text; the monthly
  tables are images.)
- Named error factors: ionosphere and magnetic storms, time of day, frequency, distance and true
  bearing of the fix, location of the station, the transmission path relative to the Earth's
  magnetic field, garbled reports, plotting errors **[A14] P**.
- Fix geometry: the nearer the angle between two bearings is to 90 degrees the better; lack of
  cross bearings degraded fixes in the South Atlantic and Indian Ocean (secondary summary)
  **[S/U]**.
- German evasion: the "Kurier" burst system sent a message in at most 454 ms (1 ms pulses, a
  25-pulse start, 20 ms space) **[RRP] S**.

## 3. Asdic and sonar: frequencies, beams and speed limits

- British 144 main set: fixed frequencies 14-22 kc/s (letters Y to H), range scales 1,000 or
  2,500 yd, 15-inch transducer, steps of 2.5 or 5 degrees, 360 degrees swept in 5-degree steps;
  the Q attachment 38.5 kc/s, 3 degrees wide horizontally, from the horizontal to 45 degrees down,
  usable to 70 degrees off the bow; the 147 "sword" 50 kc/s, depth finding to 1,200 ft and
  tracking the target's depth within 20 ft, a fan beam narrow vertically and wide horizontally,
  trainable 65 degrees in azimuth and 45 degrees vertically **[JS1] S**. Dome: 11 inches
  below the keel retracted, 4.5 ft extended; designed for 25 kn dome speed; the Canadian
  working limit 20 kn **[JS1] S**.
- The Canadian pages say the set was not usable above 15 kn because flow noise over the dome
  masked echoes; the 144 range varied with sea state, water temperature and salinity; in shallow
  water the Q beam hit the bottom and gave long echoes like reverberation **[JS1] S**.
- Lost-contact minimum range as measured in OR: about 170 yd in 1942, about 270 yd in 1945 (as
  U-boats dived deeper) **[JS1] S**; OEG averages 176, 192, 223 and 279 yd over the four
  periods July 1942 to May 1945 **[OEG] P** (already in `asdic-performance.md`).
- Ping rate for Types 144/145/147: still not found. The nearest hard data are US keying
  settings: scanning sonar 7,500, 3,750 and 1,500 yd keying ranges, the 55 ms pulse used as a
  reference in US test traces, and an anchored-vessel screen with 2, 8 or 16 ms pulses on short
  ranges **[N16] P, [N15] P**. The physical round-trip time is about 1.1 s per 1,000 yd at 1,500
  m/s.
- US keying-time design points: the receiver gain recovered with a 60 ms time constant after each
  ping, and the shortest transmit pulse of the QC set was longer than the 5 ms AVC time
  constant **[N15] P**.
- Doppler and speed: a 10-kn target gives 138 c/s shift at 20 kc/s (13.8 c/s per knot); designs
  allowed for +/-30 kn of own plus target speed **[N16] P**.
- Self-noise limit (US destroyer dome): at 10 kn the noise inside a 100-inch dome equalled sea
  state 6 ambient noise; noise pressure rose roughly with the cube of speed (+18 dB per doubling);
  echo-ranging above 10-15 kn is not feasible without a dome; a baffle gave at least 18 dB of
  screening **[N16] P**.
- Target noise at 200 yd (20-kn target, 1 kc/s band at 24 kc/s): battleship +13 dB, cruiser +3,
  destroyer or escort -2, merchant or passenger ship +6 (but -7 at 12 kn), re 1 dyne/cm2
  **[N16] P**.
- US scanning sonar tests (QH Model 2 on a submarine target, 1945): a periscope-depth submarine
  detectable to 2,000 yd with the searching ship at up to 23 kn, 1,000 yd at 25 kn, 500 yd at
  28 kn; ranges of 2,000 yd were also seen at 15-20 kn **[N16] P**. A destroyer target making 12
  kn was tracked by its screws to 1,400 yd; at 25 kn contact began at 3,500 yd and was lost at
  1,900 yd in the wake **[N16] P**; bearings from the PPI agreed with periscope bearings within
  +/-1 degree and no pings went unanswered from 150 to 1,000 yd for an hour on a stopped
  target **[N16] P**.
- US echo-range versus sea state, from the sonobuoy tests (DRSB): a submarine at 10 kn was picked
  up at 3,000 yd in a quiet sea and about 700 yd in a state 5 sea; average observer bearing error
  about +/-10 degrees **[N14] P**.
- Doppler-controlled gain gave 6-10 dB extra on a strongly dopplerised echo (QCB and XQHA)
  **[N15] P**.

## 4. Quenching, aeration and false contacts

- Own-speed quenching: see the self-noise rule above; the US figures show the cause is noise, not
  bubbles, up to 15 kn with a dome. Aeration/bubble sweep-down figures by sea state: not found in
  any NDRC volume read; the NDRC survey only says high sea states reduce listening and echo
  ranges and raise ambient noise, and that the hardness of the bottom decides shallow-water
  results (soft mud gives ranges like deep water; sand can lengthen echo ranges; rock shortens
  them through reverberation) **[N1] P**.
- Spurious echoes named by NDRC: submarine wake, disturbed water from earlier charges, wakes of
  other ships, the bottom in shallow water, occasionally the surface **[OEG] P**.
- Non-submarine targets: the analysts' category "nonsubmarine" is assessments H (presence
  uncertain), I (not a submarine) and J (insufficient evidence); they said many depth charges
  were spent on wrecks and whales; the usual practice was to drop all H, I and J attacks from a
  study; but the OEG text gives no percentage of contacts that were non-submarine **[OEG] P**. A
  published percentage was **not found**; do not invent one. Use the existing 24 % false-attack
  figure for US ahead-thrown practice in `asdic-statistics.md`.
- Operator selection: the NDRC plan rejected half of all candidates with the lowest score so that
  the worst 10-12 % of sonar officers were surely excluded **[N1] P**.

## 5. Radar and visual figures for aircraft (ASV, Leigh Light)

- ASV Mk II was a 1.5 m set; 10 cm ASV was tested successfully May 1942; German receivers
  detected ASV at about 30 miles by Aug 1942; by Jan 1943 Coastal Command nearly stopped sighting
  U-boats at night **[RAF] P**.
- Leigh Light: prototype Jan 1941; trial Mar 1941 against an illuminated corvette; May 1941
  against an unlit submarine; first sortie 4 Jun 1942 (two submarines illuminated, Luigi Torelli
  attacked); in the rest of June, five Leigh-equipped Wellingtons sighted seven U-boats in 230
  flying hours, while Whitleys using flares logged 260 hours with no sightings **[RAF] P**.
  First confirmed kill U-502, 5 Jul 1942 **[LL] S**. Only five Leigh Light Wellingtons existed
  in May 1942 and 119 were in Coastal Command at the end of 1944 **[RAF] P, [LL] S**.
- Light output: 22 million candela (as reported); another source gives the lens-spread beam about
  17-20 million, 50-90 million unspread; 24-inch (turret) or 20-inch (nacelle) lamp; weight about
  1,100 lb (turret) or 870 lb (nacelle) **[LL] S**. The light was switched on when the target was
  about to vanish in the radar's minimum range (about 1 km, 0.6 mi, for ASV Mk II)
  **[LL] S**.
- **Not found:** illumination range in yards, attack height, and cloud-base limits. Commonly
  repeated values (switch-on about half a mile, height about 50 ft) were not seen in any source
  read, so they are **U**.
- Operational limits visible in the record: Biscay patrols without Leigh Lights sank no U-boats
  in Jan-May 1942 while six aircraft were lost; the Leigh Light alone did not help once Metox
  warned boats (see `radar-and-hfdf-performance.md`) **[LL] S**.

## 6. Japanese sonar and radar (new primary data)

- Radar No. 22 (Allied: Mark 2 Model 2, 10 cm, the standard Japanese surface set, research from
  Oct 1941): peak power about 2 kW; 10 microsecond pulse at 2,500 pulses a second; I.F. 14.5 Mc/s,
  receiver gain 120 dB; range 25 km on a battleship; range error 100-250 m, bearing error 2-3
  degrees; about 500 built. Submarine version (Kai-3, two side-by-side horns on the conning
  tower, A-scope on a 75 mm tube): about 10 km on a battleship **[JR] P**. Improved versions:
  destroyer to destroyer 13 km (Dec 1943) and 15 km (Sep 1944 with a crystal mixer), battleship
  to battleship 30 km; submarine to submarine 10 km (late version; the original's figure is an OCR-uncertain 6 or 8 km); submarine to
  destroyer 9-10 km **[JR] P**. The same radar in the 1944 intelligence bulletin: 21 mi on a
  battleship, 17 mi on a carrier, 12 mi on a light cruiser, 11 mi on a destroyer, **8 mi on a
  surfaced submarine and 4 mi on a submarine with only the snorkel exposed** **[ON9] P**.
- The Army's TASE-2 (15.7 cm, 1 kW) saw ships at 20 km and submarines at 15 km nominal, but in
  practice could not find submarines beyond 2-3 km, and the Army switched to the Navy No. 22
  **[JR] P** (shows the effect of low power).
- Airborne: the first Navy aircraft set (150 MC/s, 5 kW) claimed 60 miles on a large ship
  **[JR] P**; a later US assessment says Japanese airborne radar could detect a surfaced
  submarine at about 12 miles and became important only from autumn 1944; radar warning receivers
  were fitted to most escorts by Apr 1944 and surface radar reached escorts in number only from
  about Sep 1944 **[WDR] P**.
- Japanese sonar (Type 93 echo-ranger, 1944 data): reliable echo range 2,500 yd at 6 kn own
  speed, 2,000 yd at 10 kn, 1,500 yd at 12 kn, 1,000 yd at 14 kn; bearing error about 5 degrees,
  range error about 50 yd, beam about 27 degrees; the older Type 91 was much worse; a small
  model reached about 1,000 yd with a 50-degree beam **[ON9] P**. US judgement: roughly the level
  of the US QC of about 1937; the Japanese kept hydrophones manned at sea and echo-ranged at
  least 15 minutes in every hour; no bathythermographs **[WDR] P**.
- Japanese hydrophones: a suspended set heard a submerged submarine at about 1,000 yd at 3 kn
  own speed, 1,500 yd at 5 kn, with 10 degrees mean bearing error; a PT-boat set 880, 1,100 and
  1,650 yd at 2, 3 and 4 kn; Type 93 hydrophone 500-2,000 yd with 5 degrees error; gear on a
  stopped ship could pick up submarines beyond 2,000 m **[ON9] P, [WDR] P**.

## 7. US radar reference data (accuracy and limits)

- SG surface radar: scale 15,000 / 75,000 yd, range error +/-200 yd, minimum range 600 yd, bearing
  +/-2 degrees (SG-a/SG-1); SG-3/4 minimum range 200 yd; SJ minimum range 250 yd, bearing +/-1/4
  degree with lobe switching; SC/SA air search minimum range 1,200-1,500 yd; periscope-depth
  radar ST had a 30 x 10 degree beam and +/-5 degrees bearing **[RB] P**.
- Ships are hull-down beyond 15-20 mi so echoes come from masts; a rough sea makes small-vessel
  echoes flutter; the manual says maximum ranges "have little meaning" without a performance
  standard and that duct information needs meteorological soundings **[RB] P**.
- The US submarine force in the Pacific relied on radar and periscope for long-range detection
  because Japanese radar was poor; below periscope and radar depth listening is the only sensor
  **[N14] P**.

## 8. Allied and German radar warning

- Metox (R-600): shortest wavelength 130 cm; heterodyne, so it radiated, which led to its
  abandonment; its entry cut Biscay sightings sharply after summer 1942 **[OEG] P** (matches
  `uboat-sensors-in-service.md`).
- The Biscay trial with ASV alternately on and off (September 1941): 528 flying
  hours radar-off gave 3 contacts, 541 radar-on gave 8 contacts, September 1941 **[OEG] P**
  (already in `asw-operational-research.md`).

## 9. Not found in this pass

- KTB entries with the range at first GHG contact, and any Balkon or KDB absolute range.
- Radar ducting episodes with ranges for 1940s sets (only the qualitative statement in section 7).
- ASV performance by sea state in numbers; the OEG gives radar versus visual hours per contact
  only.
- Italian sensors (listening gear and radar) beyond what is in `other-navies-submarines.md`.
- Japanese E-10 (sonar and asdic) and E-01 (submarine radar) USNTMJ reports: scans without a
  text layer; the ORD-ONI 9 bulletin and the FEAF radar survey above stand in for them.
- The web search allowance ran out during this pass; the HF/DF and sonar items above came from
  document fetches, not new searches.

## 10. Corrections and confirmations

- `uboat-sensors-in-service.md`: the open question "KDB, Balkon range" stays open; **new**:
  Balkon +70 % versus the GHG, blind sector 150-210 degrees, U-194 test Feb 1943 **[BG]**. The
  20/100 km GHG figures remain unsourced (no confirmation found).
- `underwater-acoustics-noise.md`: the 100 km convoy / 20 km ship range claim is not
  supported by the 1996 Bauer paper; his 20-25 nm figure is WWI-era. The note's suspicion that
  the figures are not primary is **confirmed**.
- `radar-and-hfdf-performance.md`: the "20 degrees" HF/DF bearing figure is **confirmed** as an
  upper-end error at 16 MHz on an uncalibrated ship set (Bauer), and the calibrated target was
  3-5 degrees **[BH]**; the gap "HF/DF bearing accuracy in degrees" is now filled by this note
  (section 2). Fix accuracy 109.4 mi mean and 82 mi median is **confirmed** from the NSA
  appendix text **[A14]**.
- `radar-and-hfdf-performance.md`: Metox lower wavelength limit 130 cm **[OEG]** confirmed (the 60
  cm figure is the receiver's harmonic band, per the SRH note, not a conflict of fact).
- `asdic-performance.md`: 14-22 kc/s and range scales 1,000/2,500 yd for the 144 **confirmed**;
  Q set 38.5 kc/s and 147 at 50 kc/s **confirmed**; the "400 yd close-range limit" is still
  unsupported; lost-contact ranges 176-279 yd **confirmed** (OEG).
- `asdic-statistics.md`: no percent of non-submarine contacts exists in OEG 51 or NDRC vol. 1;
  the gap remains.
- `underwater-acoustics.md`: the self-noise figure (noise ~ speed cubed, +18 dB per doubling)
  and 10-15 kn dome limit are **confirmed** by NDRC vol. 16 and add the destroyer target noise
  table (section 3).
- Japanese sensor ranges: new, replace the missing gap (sections 6).

## Gaps and conflicts

- GHG absolute range: no primary source; "20-25 nm" in Bauer's paper is WWI; hobby-site 20/100
  km remain unsupported. US 6,000 yd (drifting) to 1,500 yd (6 kn) is the only measured
  own-speed effect and is for US gear.
- Bauer's U-570 filter accuracies (1, 1.5, 4, 8 degrees) are quoted from a secondary paper;
  the British report in the archive describes the filters but not these figures.
- "Type 93" appears twice: an echo-ranger (6-14 kn range table) and a hydrophone; the bulletin's
  hydrophone table is garbled, so the 500-2,000 yd band is only indicative.
- Japanese Type 22 submarine range: 10 km on a battleship (Kai-3 note) versus 9-10 km submarine
  to destroyer versus 8 mi (13 km) on a surfaced submarine from the 1944 bulletin (a US estimate
  for the surface set); they describe different installations and observers.
- Leigh Light candlepower: 22 million vs 17-20 million vs 50-90 million, depending on whether
  the spreading lens is counted.
- HF/DF fix accuracy: 109.4 mi mean is the plotting-centre figure for the mid-1943 to 1945
  period; earlier-period or single-station results may differ.
- A claim of "reciprocal bearings" in Canadian ships is from one author; the cause (sense
  aerial wiring) is not stated.
