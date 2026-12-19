# U-boat sensors in service, 1939-45: performance and failure conditions

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19; text in our own words. Several pages were read through a fetch tool that summarises them, so figures are as that summary gave them. **[GHG]** Wikipedia, "Gruppenhorchgerät", `https://en.wikipedia.org/wiki/Gruppenhorchger%C3%A4t`. **[UAC-H]** uboataces.com, "German U-Boat hydrophones", `https://www.uboataces.com/hydrophones.shtml` (hobby site, no sources; lower weight). **[UAC-R]** uboataces.com, "German U-Boat radar", `https://uboataces.com/radar.shtml` (same caveat). **[A52]** uboat.net, article "Underwater sound detectors", `https://uboat.net/articles/id/52`. **[U570]** uboatarchive.net, "U 570 British Report", `https://uboatarchive.net/U-570/U-570BritishReport.htm` (read to 200000 chars). **[XXI]** uboatarchive.net, US evaluation of the Type XXI, `https://uboatarchive.net/Design/DesignStudiesTypeXXI.htm` (chars 100000-300000). **[NW]** navweaps.com, "German naval radar", `https://www.navweaps.com/Weapons/WNGER_Radar.php`. **[HOH]** search-result summary of Wikipedia "FuG 200 Hohentwiel", `https://en.wikipedia.org/wiki/FuG_200_Hohentwiel` (page itself not read). **[KC]** uboatarchive.net, "KTB notes: communications" (table of search receivers), `https://www.uboatarchive.net/KTB/KTBNotesCommunications.htm`. **[B44]** uboatarchive.net, BDU Current Order 44 (March 1944, Wanze/Borkum), `https://www.uboatarchive.net/BDU/BDUOrder44.htm`. **[B43]** uboatarchive.net, BDU Current Order 43 (June 1944, Tunis), `https://uboatarchive.net/BDU/BDUOrder43.htm`. **[CDV]** cdvandt.org, "FuMB 26 Tunis", `https://cdvandt.org/fumb26-tunis.htm`. **[UBD]** uboat.net, "Radar detectors and decoys", `https://uboat.net/technical/detectors.htm`. **[WMX]** Wikipedia, "Metox radar detector", `https://en.wikipedia.org/wiki/Metox_radar_detector`. **[WNX]** Wikipedia, "Naxos radar detector", `https://en.wikipedia.org/wiki/Naxos_radar_detector`. **[SRH1]** US Navy Ultra history SRH-025 ch. 1, `https://www.ibiblio.org/hyperwar/ETO/Ultra/SRH-025/SRH025-1.html`. **[OEG5]**, **[OEG6]**, **[OEG7]**, **[OEG11]**, **[OEG12]**, **[OEG13]**, **[OEG14]**: US Navy Operations Evaluation Group Report 51, "Antisubmarine Warfare in World War II", chapters 5, 6, 7, 11, 12, 13, 14, `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-<n>.html`. **[KT]** uboatarchive.net, Admiralty "KTB notes: tactics, cumulative edition", `https://www.uboatarchive.net/KTB/KTBNotesTacticsCumulativeEdition.htm`. **[GBL]** ghostbombers.com, "Listening and Jamming" p. 2, `http://www.ghostbombers.com/recon/Rastedter/lj02.html`. **[SNK]** Wikipedia, "Submarine snorkel", `https://en.wikipedia.org/wiki/Submarine_snorkel`. **[WHX]** warhistory.org, "Postwar Allied evaluations - Type XXI", `https://warhistory.org/2015/12/17/postwar-allied-evaluations-type-xxi/`. **[NSL]** Naval Submarine League archive, "Meeting the U-boat threat vis-a-vis the convergence of technology" (search-result summary only), `https://archive.navalsubleague.org/2010/meeting-the-u-boat-threat-vis-a-vis-the-convergence-of-technology`. **[WHS]** warhistory.org, "Allied countermeasures against the snorkel-equipped U-boat II", `https://warhistory.org/article/allied-countermeasures-against-the-snorkel-equipped-u-boat-ii?amp=1`. **[SFV]** `sensor-figures-verified.md` in this folder (A. O. Bauer, "Some hardly known aspects of the GHG", 1996, `https://www.cdvandt.org/GHG1996.pdf`, secondary; the U-570 British report and interrogation report, `https://uboatarchive.net/U-570/U-570BritishReport.htm`, primary; accessed 2026-12-19). |

Equipment lists and dates are in `uboat-equipment.md`; the escort side in `asw.md` and
`convoy-escort-practice.md`; eyesight and sighting in `visibility.md`. Countermeasures
(decoys, coatings, snorkel, evasion) are in `uboat-countermeasures-in-service.md`. This file
adds how the sensors performed and when they failed.

## Passive hydrophones (GHG and relatives)

- GHG layout: two groups of 24 elements, one per side of the bow, each with its own
  preamplifier; the operator steered the array electronically with a wheel and read the
  bearing on a goniometer **[GHG]**. The U-570 report counts 24 crystal units in a half-ring
  round the forward hydroplane on each side, 48 in all **[U570]**.
- Coverage: two sectors of 140°, with a 40° dead zone ahead and astern **[GHG]**. The array
  was fixed, so bearing quality was best abeam and worsened toward bow and stern **[UAC-H]**.
- Filters: high-pass at 1, 3 and 6 kHz plus unfiltered **[GHG]**; the captured boat's set had
  cut-offs at 0.5, 1, 3, 6 and 10 kHz **[U570]** (a conflict of detail; the report is the
  physical examination of a real set).
- Bearing resolution by filter: under 1° at 6 kHz, 1.5° at 3 kHz, 4° at 1 kHz, 8° unfiltered
  **[GHG]**. Low filter settings suited long range, high settings precise aim **[GHG]**.
  These are lab values from the captured set, not operational accuracy. Confirmed by **[SFV]**
  (British tests of the captured set, May 1942, as reported by Bauer): about +/-1° with the 6 kHz
  filter, +/-1.5° at 3 kHz, +/-4° at 1 kHz and +/-8° unfiltered (a secondary quotation of the
  trial; the U-570 report itself describes the filters but not these figures). The report's
  filter cut-offs (0.5, 1, 3, 6, 10 kHz) and 48 Rochelle-salt units are also confirmed **[SFV]**.
- Range claims: 20 km on a single ship and 100 km on a convoy **[GHG][UAC-H]**, "depending on
  sea conditions" **[UAC-H]**. **Unsourced**: the later verification pass found no primary
  source for either figure, and Bauer's only absolute figure (20-25 nm) is for the First World
  War era **[SFV]**; use them as popular claims, not measurements. A general article on wartime passive sets (not naming the GHG)
  gives, for a submarine at 4 kn, 5-10 nm on a destroyer, 3.5-7.5 nm on a cargo ship, and up
  to 50 nm on a convoy **[A52]**. The 100 km figure is probably a best-case upper bound.
- Wartime British tactical notes say the boat's sets heard an escort's ASDIC pings farther
  out than the echo would return, and close to a ping could be heard by ear **[KT]**. The
  average distance at which convoys were first sighted was 10-15 miles (16-24 km) **[KT]**.
- Operator skill: an experienced operator could tell merchant from warship and estimate speed
  and manoeuvres from the sound **[A52]**; the set gave bearing only, no range **[UAC-H]**.

### Conditions where hydrophones did not work

- Best below about 20 m depth and below about 3 kn; unusable on the surface and poor at
  periscope depth **[GHG]**.
- Own-speed limit: a general passive set stayed usable to about 6 kn; at 15 kn (only the XXI
  and XXIII could do it) range fell to a few hundred metres **[A52]**.
- To listen well the boat stopped engines (and, per the hobby page, all machinery) for a few
  minutes **[UAC-H]**. Silent evasion on motors was about 3 kn or less, and diesel boats
  stopped every 15-30 minutes for an all-round sweep **[OEG7]**.
- Diesel running submerged (snorkelling): the array was close to useless **[SNK][OEG7]**; see
  the snorkel section in the countermeasures file.
- Balkon ("balcony") array, low and forward, tested on U-194 in January 1943 to cure the
  depth/speed problem; standard on the XXI, fitted to some small VIIs **[GHG]**. Bauer gives
  about +70 % interception range against the old GHG, an array about 2.5 m lower, and a blind
  sector aft between 150 and 210 degrees (test on U-194, February 1943); no absolute Balkon
  range is given **[SFV]**. The array
  was exposed to depth-charge shock; the rotating KDB variant is called very vulnerable to
  depth charges, with no range figure given **[UAC-H]**.
- Allied estimate (1944-45, snorkel study): U-boats heard 65 % of escorts passing within
  3 miles (4.8 km) **[WHS]**.

## Active sonar (S-Gerät, SU)

- S-Gerät: about 4,000 m maximum **[UAC-H]**; its pings gave the boat away, so it was unpopular
  **[UAC-H]**. The U-570 had an empty compartment and keel hole prepared for it, nothing fitted
  **[U570]**. SU (Nibelung) paired a trainable projector with the hydrophone bearing; 4,000 m
  depending on sea state **[UAC-H]**; two captured sets existed in 1945 **[XXI]**.
- A post-war British view quoted by one article: only one wartime case of a submarine being
  detected by its own pinging had been found, and that boat was transmitting at full power at
  short range **[WHX]** (secondary; see Gaps).

## Lookouts and periscope

- Escorts' visual search was of little use because the boat usually saw the escort first and
  dived **[OEG13]**.
- Exhaust of a snorkelling boat was visible to about 4.5 km; the periscope or snorkel "feather"
  could be seen in calm seas **[SNK]**. A 1940 British Type 271 radar trial found a periscope at
  about 800 m **[SNK]**.
- Before 1943 a boat sighting aircraft dived at once, normally to about 120 ft (37 m) with hard
  rudder; from spring 1943 boats stayed up with extra flak and held fire until the aircraft
  was within about 1,000 yd **[KT]**.

## Radar (FuMO)

| Set | Antenna / fit | Range, surface ships | Range, aircraft | Other |
|-----|---------------|----------------------|-----------------|-------|
| FuMO 29 | fixed 2x6 dipoles on tower front | 7.5 km **[UAC-R]** | 15 km **[UAC-R]** | covered about 10° each side of the bow, so the boat had to circle to scan **[UAC-R]**; navweaps gives no range **[NW]** |
| FuMO 30 | hand-turned 2x4 dipoles | 6-8 km, bearing about ±5° **[NW]**; 7.5 km **[UAC-R]** | 15 km **[UAC-R]** | antenna not watertight, stowed before diving **[UAC-R]** |
| FuMO 61 Hohentwiel U | 4x6 dipoles, frame 1 x 1.4 m, 556 MHz | 8-10 km, bearing about ±3° **[NW]**; 7 km **[UAC-R]** | 20 km **[UAC-R]**; 15-25 km at 200 m height **[HOH]** | fitted from March 1944 **[UAC-R]**; antenna retracted into a tower well before diving **[HOH]** |
| FuMO 391 Lessing | for the XXI | none stated | about 30 km **[UAC-R]** | no height information; usable snorkelling at reduced range **[UAC-R]** |

- Results with FuMO 29/30 were called unsatisfactory; bearings were poor so they served
  mainly as navigation aids **[NW]**.
- Vertical polarisation gave sea clutter, and the antennas could not be used while snorkelling
  **[NW]**.
- Commanders avoided using radar until spring 1944 for fear of being detected; later it served
  for aircraft warning, shadowing and navigation **[SRH1][OEG5]**. FuMO 30 was disliked for
  limited effect and high chance of being detected; by 1944 crews preferred the passive
  receivers **[HOH]**. One weapons-history page says tests showed the set could betray the boat
  by its own radiation **[HOH]** (secondary).
- FuMO 61 variants were easier to maintain and more reliable than other Hohentwiel versions,
  but with a small, low antenna **[HOH]**.

## Radar warning receivers: what each covered and why it failed

Band table (wavelength bands as printed in the Admiralty/US table) **[KC]**:

| Receiver | Band | Antenna / indicator | In service |
|----------|------|---------------------|------------|
| Metox 600A (FuMB 1) | 130-260 cm | hand-rotated wooden cross ("Biscay Cross"); loudspeaker/phones, magic eye later | Aug 1942, banned Aug 1943 |
| Wanze G1 (FuMB 8) | 120-180 cm | fixed round dipole; CRT plus audio; auto sweep 24/s | Aug 1943, banned Nov 1943 |
| Wanze G2 (FuMB 9) | same | same; did not radiate | late 1943 |
| Borkum (FuMB 10) | 20-300 cm, untuned | same dipole; audio | Nov 1943 |
| Naxos (FuMB 7) | 8-12 cm | "Finger" antenna; audio; hand rotated | Sept-Nov 1943 |
| Fliege (Naxos add-on) | 8-12 cm (8-23 cm in the Tunis listing) | semi-parabolic reflector; not watertight | Feb 1944 |
| Mücke | 2-4 cm | small cavity horn | May 1944 |
| Tunis (FuMB 26) | 2-4 and 8-23 cm | Fliege and Mücke back to back; CRT plus audio | June 1944 |
| Athos (FuMB 35) | 2.5-4 and 8-15 cm | fixed, electronic direction | early 1945 |

Another source gives Metox as 60-265 cm, Wanze G1 120-150 cm, and Borkum 75-300 cm **[SRH1]**
(conflict; see Gaps).

### Warning ranges

| Receiver | Figure | Source |
|----------|--------|--------|
| Metox | maximum effective about 6 mi (10 km) | **[SRH1]** |
| Metox (secondary) | aircraft at 500 m heard at about 22 km, 1,000 m at about 33 km, 2,000 m at about 46 km | search summary of a hobby page; unverified |
| Wanze G1 | about 30 mi (48 km) on an aircraft at 1,000 ft (300 m); 60 mi (97 km) at 6,500 ft (2,000 m) | **[SRH1]** |
| Wanze G2 | about 37 mi (60 km) at 6,500 ft; practically no radiation | **[SRH1]** |
| Wanze (German test, Baltic, captured British set) | about 60 km at 2,000 m height; about 10 km at 50 m | **[B44]** |
| Borkum | about one quarter of Wanze output | **[B44]**; **[SRH1]** says one quarter of the G2 |
| Naxos (1943) | 8-10 mi (13-16 km) on the 10 cm radar, per prisoners; German theory 5-10 mi with much loss in practice | **[OEG14]**, **[OEG6]** |
| Fliege (German trial) | 60-70 km at 1,000 m height; about 90° receiving sector | **[B43]** |
| Tunis (Allied test of captured set) | about 15 mi (24 km) on an aircraft at 100 ft (30 m); over 40 mi (64 km) above 1,000 ft | **[OEG14]** |
| Snorkel aerial (Runddipol) | meter-band only; registered Fliege-range radar at about 1,000 m | **[SRH1]**, **[OEG7]** |

- Warning time with Fliege: about one minute **[WNX]**.
- Metox against surfaced boats: the ASV Mk II set could see a surfaced boat to about 12 mi
  (19 km), typically 5 mi (8 km) **[WMX]**; so a warning at 6-10+ km usually came before the
  boat was on the radar screen.

### Why the receivers failed

- **Wrong band.** Metox and Wanze covered only metre waves. Centimetric ASV Mk III (10 cm)
  from February-March 1943 gave no warning; attacks without warning rose sharply **[SRH1][OEG5]**.
  A March 1943 German note says the set could no longer detect aircraft **[GBL]**.
- **Bay transit statistics:** with Mk II-era radar only 13 % of Bay transits were sighted
  **[OEG5]**; with the receivers and metre-wave radar the share sighted fell to a low of about
  10 % **[OEG13]**. After the centimetric radar arrived, the share sighted rose again; by
  autumn 1943 many boats still dived on Naxos warning, but 31 % were still sighted, 44 % dived
  between radar contact and visual sighting, 25 % got away entirely (an Allied derivation
  from 149 expected contacts, 46 sightings, 65 "disappearing" contacts) **[OEG14]**.
- **Poor discrimination.** Metox could not tell signals apart and reported a Luftwaffe
  transmitter near Bordeaux from up to 80 km **[UBD]**; many false alarms. Wanze orders: short
  curves are usually interference; small side traces ("small L") nearly always mean danger but
  are not reliable; own electrical gear and radio sets caused interference **[B44]**.
- **Radiation scare.** Metox had a local oscillator that radiated weakly **[UBD][OEG14]**. After
  a captured British officer blamed it, headquarters ordered Metox off in August 1943 (message
  dated 3 August **[WMX]**; 13 August **[NSL]**). Dönitz still held the radiation
  explanation in May 1943 **[UBD]**. US analysis: Allies had already judged homing on receiver
  emissions impractical; the scare cost months and masked the real cause **[SRH1]**. Wanze G1
  radiated about 1/25 of Metox **[SRH1]**; Wanze G1 was banned November 1943, G2 did not radiate
  **[KC][SRH1]**. Borkum's output was measured as zero **[SRH1]**.
- **Naxos defects.** Original range "pitifully small" **[SRH1]**; Naxos I used vertical
  polarisation, poor against the horizontally polarised British sets; Naxos Ia used three
  crossed elements; the set was oversensitive and triggered needless dives **[UBD]**; fragile
  porcelain-rod antenna that broke **[SRH1]**. Never made in the quantities needed **[UBD]**.
  Over 1,000 Naxos I sets built (including Luftwaffe) **[UBD]**.
- **Fliege and Tunis operation.** Antenna not waterproof and brought inside before diving;
  loss of U-625 tied to difficulty removing it in time **[WNX][SRH1]**. Tunis had to turn 360° at
  least 6-8 times a minute to catch a slowly sweeping 3 cm set **[B43]** (Allied tests used about
  2 rpm **[OEG14]**, a mismatch). Check with the "Puck" test generator before use and hourly
  **[B43]**. Retract Fliege and Tunis when the boat's own FuMO radiates; both could run together up
  to 30 minutes without damage **[B43]**.
- **Antennas unusable submerged or snorkelling.** Tunis could not be used while snorkelling
  **[OEG7]**.
- **Centimetric radar kept changing.** S-band with a short pulse or an attenuated approach
  (Vixen) reduced warning; Allied tactics included no searchlight use, no sector or scan-rate
  change during the approach, and intermittent radar against Tunis **[OEG14]**. A German
  paper in June 1944 assumed aircraft sets on 10 cm turned at 1-4 revolutions a second and that
  boats on the surface were intercepted at 20-50 km **[B43]**.
- **Staff loss.** U-406 carrying a radar-investigation team was sunk 18 February 1944; a similar
  boat was lost in April 1944 **[OEG6]**.
- **Failures and reports.** Metox and Wanze breakdowns were reported by radio often enough that
  a breakdown justified return to port **[GBL]**.

## Gaps and conflicts

- GHG range: 20/100 km (Wikipedia and a hobby page, no primary; confirmed unsourced by
  **[SFV]**, whose only absolute figure is WWI-era) versus 5-10 nm on a destroyer
  and 50 nm on a convoy (a general article); the latter is far shorter. No wartime
  measured GHG detection range was found.
- KDB and S-Gerät performance in service: not found beyond 4,000 m. Balkon: relative figure only (+70 % against the GHG, blind sector 150-210 degrees) **[SFV]**; no absolute range.
- Metox band: 130-260 cm **[KC]** versus 60-265 cm **[SRH1]**; Wanze 120-180 **[KC][B44]**
  versus 120-150 **[SRH1]**; Borkum 20-300 **[KC]** versus 75-300 **[SRH1]**; Fliege 8-12 cm
  **[KC]** versus 8-23 cm in the Tunis row.
- Metox ban date: 3 August 1943 **[WMX]** versus 13 August **[NSL]** versus "August" **[KC]**.
- FuMO 61 range 8-10 km **[NW]** versus 7 km **[UAC-R]** (hobby site); aircraft 20 km versus 15-25 km.
- The Metox altitude figures (22/33/46 km) come from a search-result snippet of a hobby page
  and are not verified.
- Tunis antenna rotation 6-8 rpm (German instruction) versus about 2 rpm (Allied captured-set
  tests).
- The statement about a single wartime case of a boat being heard on active sonar comes from
  a secondary article summarising a 1948 US report; not verified.
- No figures found for crash-dive time (U-570 report diving times were outside the pages read)
  or periscope limits by sea state.
