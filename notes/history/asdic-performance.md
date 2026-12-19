# Allied active sonar (ASDIC) in service: sets, ranges, limits (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19; text in our own words, each fact tagged. **[WH]** warhistory.org, "ASDIC", `https://warhistory.org/2021/08/07/asdic/`. **[WL]** Wikipedia, "List of British Asdic systems", `https://en.wikipedia.org/wiki/List_of_British_Asdic_systems`. **[WA]** Wikipedia, "ASDIC", `https://en.wikipedia.org/wiki/ASDIC`. **[WSON]** Wikipedia, "Sonar", `https://en.wikipedia.org/wiki/Sonar`. **[AE]** D. K. Brown, *Atlantic Escorts: Ships, Weapons & Tactics in World War II* (Seaforth Publishing, 2007), Appendix IV. **[FA]** warhistory.org, "The fast German submarines versus Allied escorts", `https://warhistory.org/2020/05/22/the-fast-german-submarines-versus-allied-escorts/`. **[JH]** jproc.ca, "ASDIC/Sonar systems" (a destroyer's equipment), `https://jproc.ca/haida/asdic_sonar_sys.html`. **[JR]** jproc.ca, "Asdic and sonar in the RCN, part 4", `https://jproc.ca/sari/asd_et2.html`. **[JG]** jproc.ca, "Asdic and sonar systems in the RCN", `https://jproc.ca/sari/asd_gen.html`. **[SAN]** "ASDIC in HMCS Sackville", `http://sandblings.blogspot.com/2021/01/asdic-in-hmcs-sackville.html`. **[SER]** rnsubs.co.uk, "Trials with HM Submarine Seraph" (Sept-Oct 1944), `https://rnsubs.co.uk/index.php?PageID=1141`. **[UB]** uboat.net, "ASDIC / sonar", `https://uboat.net/allies/technical/asdic.htm`. **[LEG]** Legion Magazine, "The training gap", `https://www.legionmagazine.com/the-training-gap-navy-part-31`. **[SNK]** warhistory.org, "Allied countermeasures against the snorkel-equipped U-boat II", `https://warhistory.org/article/allied-countermeasures-against-the-snorkel-equipped-u-boat-ii?amp=1`. **[O6]**, **[O7]** US Navy OEG Report 51, chapters 6 and 7, `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-6.html` and `.../ASW-7.html`. Numbers for the US side and attack statistics are in `asdic-statistics.md`. **[SFV]** `sensor-figures-verified.md` in this folder (NDRC Summary Technical Reports vols 14-16 and the OEG Report 51 full text on archive.org, `https://archive.org/details/antisubmarinewar51ster`; RCN asdic pages at jproc.ca; accessed 2026-12-19). |

Companion files: `asdic-statistics.md` (US doctrine, OEG 51 attack figures, evasion). Related older notes:
`asw.md` (short ASDIC summary), `convoy-escort-practice.md`, `escort-ships.md`. This file adds
set-by-set detail and the conditions that degraded the sets.

## 1. How the set worked

- Active sonar: a quartz or later magnetostriction oscillator in a dome under the keel sent a
  short ping; the echo came back as a tone in the operator's ears and as a mark on the range
  recorder. Range follows from sound speed, about 4,800 ft/s (1,460 m/s) in the sets' own
  arithmetic, so a 3 s round trip is about 2,400 yd (2,200 m) **[JH]**.
- The beam was a cone, trained round the horizon by hand or motor. It could not tilt in the early
  sets, so its depression angle fixed which depths it covered (see section 4) **[WH][SAN]**.
- Domes were retractable or fixed. In mid-1942 the RCN decided every new ship got a retractable
  dome as protection from ice; corvettes, Fairmiles and converted yachts with fixed or no domes
  often lost them on logs and ice off Newfoundland **[JG]**.
- Fitting date: first ship sets tested 1920, in production 1922, a few ships in the 6th Destroyer
  Flotilla by 1923; first operational sets 1928 on A-class destroyers; all RN destroyers had a set
  early in the 1930s **[WSON][WH]**. At war's start the RN had five surface-ship set types plus
  submarine sets **[WSON]**.

## 2. Set types (British and Commonwealth)

| Type | Date | Notes | Tag |
|------|------|-------|-----|
| 112 | 1920 | some V/W destroyers and small sloops | [WL] |
| 119 | 1930 | B-class destroyers | [WL] |
| 121 | tested 1931 | first production retractable dome; D-G destroyers, some cruisers | [WL] |
| 122/123 | 1934 | detachable dome, for auxiliaries/trawlers and ships with HF alternator | [WL][AE] |
| 124 | 1934 | retractable dome, C/H/I/J/K/Tribal; first set with a range recorder | [WL][AE] |
| 127 | 1937 | sloops, frigates, older destroyers; some had Q | [WL][AE] |
| 128 | 1937 | A/L/Hunt destroyers; at least 19 wartime variants; some had Q | [WL][AE] |
| 123A/123D | 1940-45 (RCN) | corvette set, magnetic-compass bearing; about 2,500 yd under ideal conditions | [SAN][JR] |
| 141/141A | 1940-41 | US-built QCJ/QCL gear on 47 flush-deck destroyers, British recorders; no dome unless fitted with British dome | [WL][AE] |
| 144 | design from May 1941, service 1942 | first set built for ahead-throwing weapons; fixed gyro-stabilised oscillator, gyro bearing | [AE][WL][SAN] |
| 145 | about 1942 | like 144, portable dome, slower escorts | [WL][AE] |
| Q attachment | production from Apr 1943 | extra oscillator, deeper beam (section 4) | [AE] |
| 147 / 147B | trials May 1943 (HMS Ambuscade); RN service Sept 1943 | depth-finding "sword", part of the Squid system | [AE][JR] |

- The first full 144Q + 147B + single-Squid system was in HMS Hadleigh Castle (visited the USA in
  Sept 1943); the USN received 40 sets from the UK and 45 from Canada **[AE]**.
- Frequencies: 144 main set switchable 14-22 kc/s in 1 kc steps (letters Y,A...H = 14-22) **[JR]** (confirmed by **[SFV]**);
  oscillator power fell as frequency rose, and lower frequency gave more range but needed a bigger
  oscillator **[JG]**. Q: 38.5 kc/s, sent together with the main set **[JR][JH]**. 147: 50 kc/s
  **[JR][JH][O6]** (both confirmed by **[SFV]**). A set off its crystal frequency lost much of its output (a 15 kc/s oscillator
  300 c/s off) **[JG]**.
- Ships working in company had to use different frequencies, else another ship's ping came
  through as a very loud echo **[JG]**. The US rule of thumb was the same, below 2 kc/s apart
  risked interference (`asdic-statistics.md`).
- Transmitter power of a 144: estimated 300-500 W **[JR]**.
- Beam steering: control unit swept continuously or in 2.5 deg or 5 deg steps; the operator hit
  an "echo push" switch to stop the train when an echo came **[JH][JR]**.

## 3. Detection and holding ranges

| Figure | Value | Tag |
|--------|-------|-----|
| Nominal 144 main set | 2,500 yd (2,300 m) | [JH][JR]; scales 1,000/2,500 yd confirmed by [SFV] |
| Veteran estimate for 144, ideal conditions | 2,800-3,000 yd (2,560-2,740 m) | [SAN][JH] |
| Absolute ceiling, ideal conditions | 3,000-4,000 yd (2,700-3,700 m) | [JG] |
| "Typical" wartime range | about 2,000 yd (1,830 m), little changed from 1917 to late 1940s | [JG] |
| Early searchlight sets (1928 on) | up to 3,500 yd, 20-40 kc/s, ineffective above 15 kt | [WH] |
| 1940 operators | contact out to about 2,000 m | [WH] |
| 1930s trials | initial detection about 1,500 yd, "inefficient search tool" | search summary of an Australian Sea Power Centre paper, unverified |
| Q attachment, nominal | 1,000 or 2,500 yd selectable (some tables say 1,200) | [JR][JH] |
| 147B | 1,000 (units unclear) range scale; depth within 20 ft | [JH] |
| Seraph trial echo range, escort at quiet speed (up to 16 kt) | just over 4,000 yd (3,660 m) | [SER] |
| Same, escort at 20 kt | 2,600 yd (2,380 m) | [SER] |
| Aural echo range in "average" conditions | 1,600 yd; recorder 1,300 yd; poor conditions minus 700 / 500 yd | [SER] |
| Once held, boat kept in contact | 1,200-2,000 yd (U-202, June 1943) | [U202 in `asdic-statistics.md`] |

- Typical range at first contact was well below the maximum; contact regained was typically near
  the maximum **[USN manual in `asdic-statistics.md`]**.
- Contact held on a deep boat in clear mid-Atlantic water in 1943 gave "clear returns"; the same
  gear in the English Channel gave poor ones **[SNK]**.

## 4. Beam geometry, minimum range and dead time

- Early sets' beam was about 10 deg below the horizontal (Type 123 fixed at about 6 deg below),
  leaving a dead zone under the beam where a deep boat could not be seen **[JG][SAN]**.
- Early searchlight sets had a dead zone of about 200 yd **[WH]**.
- Loss-of-contact rule: contact is lost when range drops to about five times the target depth in
  the early fixed-beam sets (a secondary summary; sources give it as a rule of thumb) - and the US
  manual put it the other way: range in yards at loss of contact roughly equals depth in feet
  (see `asdic-statistics.md`). Both say a deeper boat is lost farther out.
- Measured lost-contact range: about 170 yd in 1942, about 270 yd in 1945, because U-boats dived
  deeper when attacked **[JH]**; US data 176 yd (Jul-Dec 1942) to 279 yd (Mar 1944-May 1945)
  (`asdic-statistics.md`; confirmed against the OEG text by **[SFV]**). The RN doctrine figure was loss at about 300 yd, attack decided at about
  500 yd, at 15 kt **[UB]**.
- Blind (dead) time with depth charges: a minute or more between losing the echo and the
  explosion, enough for a submarine to move up to about 300 yd (275 m) **[search summary of
  RP-23 "How to Sink a Submarine", unverified]**.
- Q attachment: a 3 deg wide wedge in the horizontal, covering from horizontal to 45 deg below,
  usable up to 70 deg off the bow, fixed 15 deg down in the dome, 38.5 kc/s **[JH][JR][AE]**. It
  measured depths of 300-700 ft **[AE]**; later literature says accurate attacks were possible
  to about 800 ft with Q **[O6]**. Procedure: switch to Q at about 1,500 yd **[AE]**, just before
  instant echoes would drown the target **[SAN]**. Fitting took 2-6 days; 127 and 145 could be
  fitted afloat, 128 and 144 needed a dock **[AE]**.
- Q even so did not remove blind time with depth charges; contact was always lost before the
  drop **[search summary, unverified]**. A creeping-attack second ship was still used.
- Type 147B "sword": fan beam, narrow in the vertical and wide in the horizontal, trained up to
  65 deg and tilted up to 45 deg; the operator tilted until the echo vanished, reversed until it
  returned and went on to the far edge; the centre of the two edges printed on the depth
  recorder gave depth in feet. Mounted ahead of the main set so as not to interfere with it
  **[JH]**. Set Squid fuzes to about 20 ft, only on boats below 100 ft **[O6]**; "tracks within
  20 ft" **[JR][JH]**. Beyond 1,200 ft depth reading not covered **[JR]**.
- Ahead-throwing weapons (Hedgehog, Squid) let a ship fire while the echo was still held,
  which cut blind time (see `asw.md`).

## 5. Search procedure

- Sweep: 45 deg either side of the course in 5 deg steps, one ping per step, each step several
  seconds (RN) **[UB]**; the RCN ship rule: sweep from 30 deg on one bow to 5 deg past the bow on
  the other side and back, until contact **[JG]**. The 144 could also sweep all round in 5 deg
  steps **[JR]**.
- On contact the operator reported type, range, bearing and any Doppler to the bridge; the
  keying interval was shortened to cut lag as the target closed **[JG]**.
- Recorder: specially treated paper (starch/iodide, brown mark; some cadmium iodide, yellow);
  rolls 30 yd (one roll only), a black edge mark warned of the end; recorder normally on only when
  a contact was investigated and in the attack; paper speed "cruising" in search, "attacking" on
  contact. Paper had to go into an airtight tank **[JH]**.
- Crew at action stations: four in the sonar control room; the left operator calls bearings,
  centre one trains and releases charges, the right one runs the range recorder **[JH][JG]**.
  A watch normally had two operators on the set and standby alternating **[JG]**.
- A combined search proposed after trials against fast boats: two asdic sweeps of 80 deg each
  side (about 6 min) then two all-round hydrophone sweeps (about 40 s) **[SER]**.

## 6. Conditions that degraded or defeated ASDIC

### Own speed
- Echoes were hard to hear above about 15 kt because flow noise over the dome masked them
  **[JH][JR]**; RN doctrine put the noise limit at about 18 kt **[UB]**; 144 trials: still
  4,000 yd at up to 16 kt, 2,600 yd at 20 kt, effectively lost at about 22 kt **[SER]**. Domes had
  to be raised above 20 kt to avoid damage **[JG]**.
- Own-ship hydrophone noise: no noise from a 6-kt ship, rising sharply to 9 kt and plateauing to
  12 kt; at 12 kt it masked echoes beyond 800 yd in poor conditions; at rest the ship's own set
  heard a 5,500 yd noise range, 2,000 yd at 16 kt **[SER]**.

### Sea state and weather
- Rolling, pitching and heaving in bad weather made good contacts hard **[UB]**.
- Heavy seas: dome housed when steaming into heavy seas, shoal water, entering harbour **[JR]**.
- Magnetic compass bearing in corvettes jumped in heavy seas and after depth charges, spoiling
  the plot **[SAN]**.
- Wave noise, marine life, other ships and the ship's own motion all degraded echoes **[JG]**.
- US data on incidents: damage rate fell from 20% (calm) to 10% (moderate) to 1% (rough) - see
  `asdic-statistics.md` **[O11]**.

### Water structure
- Sound speed depends on temperature, pressure, salinity; temperature layers could bend the
  beam and make the set useless; rough water and layers reduced reliability and boats dived
  under them **[JG][UB]**.
- Mixed bathythermograph rules from the USN manual (above/below layer ranges) are in
  `asdic-statistics.md`. Gibraltar Strait: variable density made echo ranging unreliable **[O6]**.
- Shallow water: Q beam hit the bottom and gave long reverberation-like echoes, stronger than the
  main beam; the effect vanished in deep water **[JH][JR]**. Inshore reverberation drowned weak
  echoes; wrecks and rocks looked like boats **[O7][SNK]**.

### Wake and false contacts
- Whales, fish shoals, vertical currents, ship wakes gave false alarms, worst with green
  operators **[UB]**; the operators also had to tell wrecks and rocks apart **[JG]**. In the
  English Channel (June 1944) several contacts were dismissed as fish; the sea bed was rocky and
  tidal **[SNK]**.
- Support groups were assigned coastal sectors to learn seabed and wreck echoes; a survey of
  wrecks in British waters helped **[SNK][O7]**.
- Doppler: a moving target changed the echo pitch. In the Seraph trial the shift was audible by
  ear out to 2,700 yd at 12 kt when the echo was held to 1,700 yd on the beam **[SER]**. Bubble
  decoys showed no Doppler **[USN manual]**.

### Target aspect
- Beam-on submarine: 12 kt target held at 1,700 yd; stern-on only 750 yd. Within about 15 deg of
  bow or stern the range halved **[SER]**. Streamlining did not reduce the beam echo versus a
  boat of her size **[SER]**.

### Surfaced targets and night
- A surfaced boat at night was "rather difficult to detect by Asdic" and fast and manoeuvrable
  **[O2 in `asdic-statistics.md`]**; escorts therefore needed radar and star shell.

### Counter-measures by U-boats (brief; decoys are covered in other notes)
- Deep dives to 200 m (650 ft) from 1942 **[UB]**; low speed and silence under a layer **[UB]**;
  bottoming in poor sound conditions **[O7]**; sudden turns when contact was lost; going stern-on;
  bubble pellets **[UB]**; rubber coating of hulls reducing echo strength (noted by the Admiralty
  in Nov 1944) **[SNK]**; against a fast Type XXI (17 kt submerged hoped, operational depth
  135 m, test depth 200 m) the escort's own speed noise left it blind **[FA][SER]**.

## 7. Operators

- Operators needed to classify every contact by type, distance, direction; to recognise Doppler;
  to distinguish whales, fish, wrecks, rocks, water conditions **[JG]**.
- Training: three-week "ping" period against a Dutch submarine for the first corvette crews
  (Halifax) **[LEG]**; SD and HSD courses, attack-table simulation, then practical work at sea
  against a submarine **[JG]**. The hardest skill was recognising and holding a real target;
  shortage of submarine targets ("clockwork mice") lasted all war **[LEG]**.
- Watches: two on, two off or four on, eight off; alternating an hour on the set and an hour on
  lookout; sustained listening gave severe fatigue ("ping merchants") **[JG]**. USN manual:
  two operators per 4-hour watch, swapping every half hour (`asdic-statistics.md`).
- Secrecy kept few people able to repair an oscillator at sea; changing one (400 lb) took about
  an hour with the hull open 7 ft below the waterline **[JG]**.

## Gaps and conflicts

- Typical range: 2,000 yd **[JG]**, 2,500 yd **[JR]**, 2,800-3,000 **[SAN]** and 4,000 yd in the
  Seraph trial **[SER]**; different sets and conditions, not reconciled.
- Q range given as 1,000, 1,200 and 2,500 yd by different pages; one source said 400 yd for the
  close-range limit but gave no basis; the verification pass still found no support for it **[SFV]**.
- Loss-of-contact rule: "five times depth" (range = 5 x depth) vs the US manual "yards equals
  feet" (range = depth in ft ≈ depth/3 in yd); they differ by a factor of 1.7 and are
  different sets' beam shapes.
- Ping rate: no source gave one for 144/147; the US keying table (`asdic-statistics.md`) gives
  1.25 s per 1,000 yd.
- No source found with "quenching" figures by sea state; only the US incident table and
  qualitative statements. Frequencies of the 123/124/127 series not found.
- Several figures come from search-engine summaries of pages I could not fetch (marked
  "unverified"): the Australian paper and the RP-23 article.
