# Active sonar: US doctrine, attack statistics, U-boat evasion (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19; text in our own words, each fact tagged. **[FUSA]** *United States Fleet Anti-Submarine Instructions*, Part I, Surface Craft (1944 sonar gear), `https://ibiblio.org/hyperwar/USN/ref/ASW-Convoy/ASW-Convoy-1.html`. **[O11]** US Navy OEG Report 51 (Sternhell and Thorndike, 1946), chapter 11 "Attacks by Surface Craft", `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-11.html`. **[O10]**, **[O8]**, **[O7]**, **[O6]**, **[O5]**, **[O2]** the same report, chapters 10, 8, 7, 6, 5, 2 (`.../ASW-10.html` etc.). **[U651]** U-boat Archive, U-651 interrogation report, `https://uboatarchive.net/Int/U-651INT.htm`. **[U202]** U-boat Archive, U-202 interrogation report, `https://uboatarchive.net/U-202A/U-202INT.htm`. **[UB]** uboat.net "ASDIC / sonar", `https://uboat.net/allies/technical/asdic.htm`. **[SNK]** warhistory.org "Allied countermeasures against the snorkel-equipped U-boat II", `https://warhistory.org/article/allied-countermeasures-against-the-snorkel-equipped-u-boat-ii?amp=1`. **[NW]** navweaps.com "US ASW weapons general notes", `https://navweaps.com/Weapons/WAMUS_ASW.php`. **[WA]** Wikipedia "ASDIC", `https://en.wikipedia.org/wiki/ASDIC`. **[SER]** rnsubs.co.uk Seraph trials, `https://rnsubs.co.uk/index.php?PageID=1141`. Set-by-set detail is in `asdic-performance.md`. |

## 1. US sets and doctrine (1944 manual)

- Names: QC (the standard destroyer set, on all US destroyers at the war's start), QB/QBF, QG,
  WEA, QBE; the manual's tables cover QC, QBF, QG, WEA/WEA-1, WEA-2/QBE **[FUSA]**. The US
  sonar of the time used magnetostriction and Rochelle-salt crystals, replaced during the war by
  ADP crystals; the standard US scanning set at the end of the war ran 18 kc/s **[WSON]**.
- Automatic keying intervals (round trip at 4,800 ft/s): 1,000 yd = 1.25 s, 2,000 yd = 2.50 s,
  3,000 yd = 3.75 s, 4,000 yd = 5.00 s, 5,000 yd = 6.25 s, 10,000 yd = 12.5 s. QC offered 1,000,
  2,000, 5,000, 10,000 yd; QBF offered all six; QG only 3,000 and 5,000 yd; WEA 1,000 and 3,000
  yd (5,000 ft/s assumed) **[FUSA]**.
- Pulse (signal) length on a double-scale set: 30-40 yd on the short scale, 150-170 yd on the
  long scale; use the long signal in search when the expected maximum range exceeds 2,000 yd;
  shift to short scale about 200 yd inside the short scale's limit **[FUSA]**.
- Limiter setting about 15 considered best; bearing wheel steps down to 1 deg; receiver tuning
  checked once per watch, driver tuning once a day **[FUSA]**.
- Frequencies within 2 kc/s of each other interfere, so such ships should not be adjacent in
  the screen **[FUSA]**.
- Two operators per 4-hour watch, swapping stations every half hour **[FUSA]**.
- Recorder drill: report range every 200 yd to 1,000 yd, then after each bearing, calling at
  1,200 and 700 yd; ignore the trace inside 500 yd (deep pattern) or 300 yd (shallow pattern);
  needs at least 3/4 in of trace for range rate; usable depth-attack range about 300-500 yd
  **[FUSA]**. Stopwatch firing-time drills were laid down in case the recorder failed **[FUSA]**.
- Maximum echo ranges at normal search speeds were "rarely over 3,000 yd"; over 2,500 yd was
  called unattainable with 1944 gear; 5,000 yd keying only if the submarine was within a 30 deg
  arc **[FUSA]**. Heavy-weight gear on a large ship with a constant temperature to 50 ft and
  wind below force 5 should exceed 2,500 yd; a short range in wind below force 4 meant faulty
  tuning or gear **[FUSA]**.

## 2. Search plans and speeds (USN)

- Assured echo range = range at which a submarine at its worst depth still gives a recognisable
  echo, from bathythermograph data; speeds above 15 kt reduce it **[FUSA]**.
- Screens: loose screen, key interval equal to the maximum echo range (3,000 yd if the estimated
  maximum at periscope depth exceeds 2,000 yd, else 2,000); tight screen, key interval equal to
  assured range, ships 1.5 x assured range apart; retiring searches 1.75 x assured range **[FUSA]**.
- Sweep: 180 deg recommended for a single set at normal speeds; efficiency drops if the head
  moves over 5 deg between pings; sweeping abaft 110 deg relative bearing is inefficient
  **[FUSA]**. Search speeds 10-20 kt; fastest practicable preferred, limited by fuel, sea state,
  machinery and echo conditions **[FUSA]**.
- Assumed escape speed of a submarine from last contact: 5 kt for half an hour, 3 kt for the next
  2.5 h, then 2.5 kt; schnorchel boats get a stretched "time late" (e.g. 3 h or more counts as
  4.5-5.5 h) **[FUSA]**. Retiring searches last about 20 h; "Observant" box if the ship can reach
  the last position within 10 min **[FUSA]**.
- Regaining contact: retiring plan correctly used regained contact in 44% of cases, wrongly
  used 28% (late 1944-45, British data) **[O7]**.
- Lost contact: run out 500 yd, turn at least 20 deg toward the submarine's likely movement;
  after 1,000-1,500 yd with nothing, head for the last estimated position **[FUSA]**.
- Creeping attack: assisting ship holds the submarine 1,000-1,500 yd off (type one) or
  1,500-2,000 yd (type two); the attacker closes at 5 kt with its set off; pattern at 15 kt in
  an ordinary deliberate attack **[FUSA][WA]**.

## 3. Water conditions (manual)

- Submarine above the thermocline: maximum range about 2/3 to 4/3 of the surface-ship's range;
  within or under a sharp thermocline in deep water: below 50% (the "layer effect") **[FUSA]**.
- With a constant temperature to 30 ft and surface range over 2,000 yd, a near-surface boat is
  held at 2/3-3/4 of surface range; surface range under 2,000 yd, about equal; deep water with
  temperature falling with depth, a moderate-depth boat can be held at 1.5x the surface
  range; a drop of over 1 deg F in the top 30 ft can give over twice the surface range at 200 ft
  **[FUSA]**. Bathythermograph predictions are unreliable in shallow water **[FUSA]**.
- A genuine target echo arrives over an arc of about 20 deg plus the angle the boat subtends;
  a wake echo is wider **[FUSA]**.
- Bubble-screen decoys show no Doppler and the boat should come out of them during a wide sweep
  **[FUSA]**.
- Depth guess: range in yards at loss of contact roughly equals the boat's depth in feet;
  dives are typically 150-250 ft, possible 300-800 ft; patterns centred at 525 ft; boats deeper
  than 400 ft need a two-ship attack and no mortar-type projector **[FUSA]**.

## 4. Attack statistics (OEG 51)

- Error of the sonar fix: bearing about 2 deg with the bearing-deviation indicator, 4-5 deg
  with cut-on method; probable range error about 11 yd **[O11]**.
- Depth error from US gear "very large"; Squid's depth gear assumed 30 ft standard error against
  a 200-ft boat **[O11]**.
- Average lost-contact range by period: 176 yd (Jul-Dec 1942), 192 yd (Jan-Jul 1943), 223 yd
  (Aug 1943-Feb 1944), 279 yd (Mar 1944-May 1945; confirmed against the OEG full text by `sensor-figures-verified.md`). Below about 1,000 yd of maximum range attacks
  become difficult **[O11]**.
- Blind time: stern-dropped charges a minute or more; ahead-thrown as little as 15 s; example
  50 s between losing contact and the explosion; depth charge sink time 20-25 s to depth,
  Hedgehog 12 s including flight **[O11]**. Hedgehog sink rate 22-23.5 ft/s; 200 ft takes about
  17 s, 600 ft about 34 s at 200 yd range **[NW]**.
- Average radial error of a stern-dropped pattern against a target moving 0 / 3 / 5 / 7 kt:
  55 / 91 / 99 / 124 yd; evasive 5 kt 117 yd; 7 kt 152 yd; evasive 3 kt after losing contact
  inside 100 yd 55 yd, highly evasive 5 kt beyond 100 yd 170 yd; Hedgehog on a held contact at 3 kt
  evasive 41 yd **[O11]**.
- False attacks: 370 of 1,148 ahead-thrown practice-time attacks (24%) were not on a submarine
  (12% San Diego, 31% Key West) **[O11]**.
- Probability of regaining contact after loss: single ship 0.54 (Jan-Jul 1943), 0.68 (Aug 1943-Feb
  1944); a coordinated group about 0.8 and 0.9; range 0.5-0.9 **[O11]**.
- Kill probability per attack, theory: nine depth charges 6%, nine proximity charges 24%, Hedgehog
  (24 bombs) 28%, 16-bomb Mousetrap 28%, Squid 16% (3 bombs) or 26% (6) **[O11]**.
- Operational per-pattern rates, British: depth charge 5.4% (1H 1943), 4.0% (2H 1943), about 6%
  (1H 1944), 5.1% (2H 1944), 7.0% (Q1 1945); Hedgehog 7.5%, 15.4%, 28.1%, 23%; Squid 18.2% single,
  33.3% double (2H 1944), 62% (Q1 1945) **[O11]**. All Allies Aug 1942-Jun 1944: depth charge 4.0%,
  Hedgehog 8.0%; US May 1944-May 1945: 4.5% and 9.9% **[O11]**. A 1943-44 British analysis: 5% per
  depth-charge pattern, at least 15% per Hedgehog pattern, about 20% per Squid attack **[O7]**.
- Sonar conditions, incidents (US): good-fair 120 incidents, 27% damaging; poor-bad 74 incidents,
  5% damaging **[O11]**. Sea state: calm-slight 16 incidents, 20% damaging; moderate 50, 10%; rough
  and above 13, 1% **[O11]** (small samples; the criteria for "good" and "bad" are not defined).
- Echo-ranging attacks on U-boats by US ships: 1943 85% no serious damage, 10% major, 5% sunk;
  1944 65% / 5% / 30% **[O11]**.
- Coordinated (two-ship) attacks beat single ones: Atlantic/Med Jan 1943-Feb 1944 17% vs 5%;
  Mar 1944-May 1945 55% vs 12%; Pacific 21% vs 9% **[O11]**.
- Sinking and damage per surface-craft attack, Atlantic/Med: Period IV (Jan-Sep 1942) 15%/5%;
  V (Oct 1942-Jun 1943) 25%/10%; VI (Jul 1943-May 1944) 30%/20%; VII (Jun 1944-Apr 1945) 35%/30%
  **[O8]**. Period VI average: 3 patterns per attack, 6% per depth-charge pattern, 11% per
  Hedgehog pattern **[O6]**.
- Surface craft sank about 5.0 of 13.0 U-boats a month over the whole war (aircraft 5.1) **[O8]**.
- Early war (to spring 1941): surface craft made about 25 attacks a month and sank or probably
  sank 13 of 23 U-boats lost in the Atlantic **[O2]**.
- Second Escort Group sweep, one 27-day patrol: six kills in 20 days, each costing about four
  hours and 106 depth charges **[O6]**. U-202 was held for 14.5 h by the group before surfacing
  **[O5]**. HMS Spey (147B with Q) forced two U-boats up in two days with single ten-charge patterns
  **[O6]**.
- Sonar's weight in escorting a convoy: screens expected to intercept 50-75% of approaching
  submarines in good sonar conditions; 16 escorts around a convoy each cover about 2 miles,
  an effective sonar detection range of about 1 mile in the night-surface model **[O10]**; a large
  convoy's own noise can triple the escort's useful hydrophone range **[O10]**.
- Escort count vs losses (1941-42, North Atlantic): ships sunk per attacking U-boat 0.88 with
  1-4 escorts, 0.75 with 5-9, 0.34 with 10-15 **[O10]**; each added escort cut sinkings by about
  0.075 **[O10]**.
- In 1943 about 70% of attacks on convoys were still frustrated by escorts early in the year; radar
  more than HF/DF or sonar detected surfaced boats **[O5]**.
- Inshore 1944-45: wrecks, bottoming, reverberation gave boats "almost complete immunity" from
  detection; once held and identified, kill chance about 50% (invasion); lethal attack rate
  peaked near 50% in June 1944, fell to about 20% late 1944, about 30% early 1945 **[O7]**. The
  Admiralty reckoned a 8% chance of detecting a boat approaching a convoy in coastal water; ten
  passes over boats yielded one contact in an Aug 1944 Ultra study; a boat could hear 65% of
  escorts passing within 3 miles **[SNK]**. Detection in sea state 2, 150 ft water for a snorkelling
  boat at 60% chance: 15-ft asdic at 10 kc/s 6,000 yd, at 20 kc/s about 4,200 yd; ship hydrophone
  under 2,000 yd **[SNK]**.

## 5. How U-boats met it

- Attack depth: 12.5 m (41 ft) in rough weather, up to 18 m in calm; after an attack to 30 m;
  hunted to 120-160 m **[U651]**. Boats said British charges were set to 170 m at most (they
  were wrong: British heavy charges went to 500 ft, 700 ft effective) **[U651][U202]**. U-202
  went below 800 ft and was out of reach of the pistol settings of 500 ft **[U202]**.
- The pinging gave no direction: it sounded like a big clock on all sides; doubled ping rate then
  silence meant an imminent attack; a captured crew believed asdic could not work while charges
  were exploding **[U651]**.
- Speeds: submerged cruising 2-5 kt, maximum 6-7 kt; surface 12-14 cruise, 17-18 kt flat out for
  about 30 min **[U651]**; U-202 3 kt submerged, 14 surfaced **[U202]**.
- Hunts: British hunters believed to attack at intervals for 5 h; U-651 absorbed 16 patterns in
  about two hours before surfacing; 21 h maximum submergence **[U651]**. U-202 used 76 pressure-
  tank blowing charges in 14 h, lost contact for about 10 min after a large course change
  (coinciding with a recorder fault), surfaced at the end of its air and battery **[U202]**.
- Lie on the bottom: U-202 spent 36 h bottomed in about 300 ft (Dec 1941) **[U202]**; in 1944 the
  Admiralty expected bottoming whenever a hunt approached **[SNK]**.
- Stern-on aspect, slow speed and under a layer halved the echo range (`asdic-performance.md`
  **[SER]**). A slow boat could still be heard by the escort's own hydrophone; at 9-12 kt a
  submarine gave out noise to 4,000-5,000 yd **[SER]**.
- Commonly reported evasions: stern chase through the wake, sharp turn when contact is lost,
  churning the water, chemical bubble pellets, deep dives **[UB]**.

## Gaps and conflicts

- OEG 51's Table 6/7 columns (A-G, A-E categories) are read from an OCR transcription and the
  source itself said they are unclear; sample sizes small.
- "Kill probability per barrage" tables use different periods for British and US data; mixing
  them overstates precision.
- 1944 manual: "assured range" values are an assumption (to be computed from BT), no absolute
  figure; the 2,500 yd cap is a doctrinal statement, not a measurement.
- No source found for percentage of sonar contacts classified as non-submarine in the Atlantic
  (only the 24% false-attack rate in US ahead-thrown practice attacks); the verification pass
  checked OEG 51 and NDRC vol. 1 and found no such percentage there either (`sensor-figures-verified.md`).
- U-boat prisoners' beliefs (depth limits, asdic not working during charges) are as reported by the
  interrogators, partly wrong.
- The 8% coastal detection chance and the 57%/36% Admiralty assessment accuracy come from
  secondary articles; second one not verified (a National Archives entry lists a 1944 report on
  operator errors; contents not seen).
