# Anti-submarine operational research: convoys, escorts, air cover, search (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19, text and tables restated in our own words. The main source is the US Navy Operations Evaluation Group Report 51 (1946, by Sternhell and Thorndike), chapter pages at `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-<n>.html`: **[E2]** ch. 2, **[E3]** ch. 3, **[E4]** ch. 4, **[E5]** ch. 5, **[E6]** ch. 6, **[E7]** ch. 7, **[E8]** ch. 8 (summary), **[E9]** ch. 9 (independent shipping), **[E10]** ch. 10 (convoys), **[E11]** ch. 11 (surface attacks), **[E12]** ch. 12 (aircraft attacks), **[E13]** ch. 13 (offensive search), **[E14]** ch. 14 (radar and German countermeasures). **[AS]** ASPI Strategist, "Graph of the week: safety in numbers", `https://www.aspistrategist.org.au/graph-of-the-week-safety-in-numbers/`. **[NR]** Naval Review, "Some reflections upon the Battle of the Atlantic ... and historic maritime operational research III & IV", `https://www.naval-review.com/news-views/some-reflections-upon-the-battle-of-the-atlantic-1939-1945-and-historic-maritime-operational-research-iii-iv/`. **[BW]** web-search summaries (not opened pages) of Budiansky's "Blackett's War" review, a Nature 1948 article by Goodeve, Lancaster University OR history pages and an IJNH article, from search results of 2026-12-19. **[UK]** Roskill-series volume II (British official history), chapter 8, `https://ibiblio.org/hyperwar/UN/UK/UK-RN-II/UK-RN-II-8.html`. **[R]** search summary of a 1945 press statement and Canadian Navy page (see Gaps). |

The pages were read through a fetch tool that summarises them; the report's equations and
figures (as pictures) were not available, so only figures stated in text or tables appear.
"Sweep rate" = area searched per hour (square miles per hour, sq mi/h); "sweep width" =
effective width of the strip a searcher clears. Ship and tonnage totals by period are in
`submarine-campaign-statistics.md`. Escort practice and equipment: `convoy-escort-practice.md`,
`asw.md`.

## 1. Why convoys worked (contact, approach, kill)

The report's chapter 10 splits the benefit of convoy into three multiplied factors **[E10]**:

1. **Fewer contacts.** A hundred independent ships offer 100 chances of being sighted; the same
   ships in two 50-ship convoys offer 2. A big convoy is easier to spot, but only slowly:
   detection range grows roughly as the cube root of the number of ships. Assumed visual
   case (ship hull seen at 4 mi, smoke at 24 mi, each ship smoking 10 % of the time): average
   sighting range 6 mi for one ship, 11 mi for an 8-ship convoy, 23 mi for a 64-ship convoy.
   Contacts per ship fall about 16-fold between 1 and 64 ships; at the average size of about 30
   ships the contact rate per ship is about one tenth of an independent's **[E10]**. The
   same logic gave sonar range on a 50-ship convoy of about 3 times that on one ship in good
   conditions; US submarine radar ranges were about 35 % longer on a 3-4 ship convoy than on a
   single ship; aircraft radar ranges on large Atlantic convoys were 10-25 % longer **[E10]**.
2. **Fewer approaches.** Escorts and aircraft stop a share of boats before they reach firing
   position. Planning figures: aircraft meant to stop at least half the approaches, a sonar
   screen 50-75 % in good conditions; fewer than a quarter (revised: about a half) as many
   approaches per 100 contacts as against independents **[E10]**. Early in the war about 70 %
   of attempted attacks on North Atlantic convoys were frustrated by the escorts **[E5]**.
3. **More sinkings per attack.** An attacked convoy loses more ships per salvo than an
   independent (at most 1 ship, average 0.5-1), estimated 2:1 (at most 3:1). An example salvo
   of 4 torpedoes from 2,000 yd abeam, 5,000 yd range, ship length 140 yd gave 1.76 expected
   hits **[E10]**.

Product: convoys should lose about one fifth of an independent's rate, which matched the
observed monthly loss ratio of about 4 % (convoys) to 20 % (independents) in early 1942
off the US coast **[E10][E4]**. If about 10 boats could be homed onto each contact, convoy and
independent loss rates would be equal; this is why wolf packs and shadowing were the German answer **[E10]**.

## 2. Convoy size (the Blackett result)

- Operational-research staff (Blackett's group, early 1943) used the 1941-42 pack-attack
  records and found about one ship sunk per successful attack, nearly independent of convoy
  size; so with equal escort strength the absolute loss per convoy is about the same and
  the percentage loss falls roughly in inverse proportion to size **[NR][BW]**. A review of
  Budiansky's "Blackett's War" says the first OR analysis had seemed to favour small
  convoys, and that the perimeter-versus-area explanation came from another analyst: a convoy of
  twice the radius holds four times the ships but has only twice the perimeter, so about twice
  the escorts guard it equally **[BW][AS]**. A rough planning rule quoted in a search summary:
  escorts = 3 + N/10 for N ships (so 60 ships need 9) **[BW]**.
- Table 3 of [E10], wolf-pack attacks on North Atlantic convoys, 1941-42:

| Convoy size (ships) | Pack attacks | Avg ships | Avg escorts | Avg boats in pack | Ships sunk per attack | Ships sunk per boat |
|---|---|---|---|---|---|---|
| 0-14 | 1 | 11 | 4.0 | 4.0 | 7.0 | 1.8 |
| 15-24 | 8 | 20.4 | 6.5 | 6.5 | 4.8 | 0.7 |
| 25-34 | 11 | 29.7 | 6.8 | 5.1 | 5.6 | 1.1 |
| 35-44 | 13 | 38.5 | 6.1 | 5.8 | 6.1 | 1.1 |
| 45-54 | 7 | 78.3 | 6.5 | 5.2 | 4.9 | 0.9 |
| 55+ | 2 | 62.5 | 8.0 | 7.5 | 9.0 | 1.2 |

  (The "78.3" average for 45-54 is as printed and is not inside its own size band; it is
  probably a transcription error. Samples are tiny.) Ships sunk per boat stays about 1 for
  convoys of 15 and more.
- Table 5 of [E10], western North Atlantic, Jul 1942 - Mar 1943, 114 convoys, 160 ships sunk:

| Merchant ships per convoy | Attack-days per convoy | Sinkings per attack-day | Sinkings per convoy | Escorts |
|---|---|---|---|---|
| 10-29 | 0.5 | 1.9 | 0.9 | 6.5 |
| 30-49 | 0.4 | 2.7 | 1.0 | 6.4 |
| 50-69 | 0.5 | 2.3 | 1.0 | 6.8 |

  About one ship per convoy crossing regardless of size, so a ship in a 50-69 ship convoy
  faced about one third the risk of one in a 10-29 ship convoy.
- Japanese convoys attacked by US submarines, Jul 1942 - Mar 1943: merchant ships sunk per
  convoy rose with size for small convoys: 1 ship, 0.23; 2, 0.36; 3, 0.42; 5, 0.71; 7, 0.87;
  10, 1.07; 13-14, 1.60; 15-20, 1.10 (1,222 single-ship "convoys", 400 pairs, only 7 of 15-20)
  **[E10]**. Unlike in the Atlantic, small-convoy sinkings kept rising with size.
- A later analysis of 1941-42 Atlantic data found only about 13 % correlation between
  convoy size and sinkings, the few extra losses in the biggest convoys being attributed
  to their slower speed and longer assembly time **[AS]**.
- Convoy-size trade-off for the same ships and escorts (10 ships and 1 escort ready daily,
  6 days in danger, 12 flying hours/day): convoys of 30, 60 and 90 ships (3, 6, 9 escorts)
  have relative loss rates per ship 1.00 / 0.26 / 0.09 once size (1 / 0.69 / 0.56), escort
  count (1 / 0.75 / 0.55) and air cover (1 / 0.50 / 0.30) are combined; a 90-ship
  convoy was about 1/10 as dangerous per ship **[E10]**. Cost: 15 days in port rising to 20
  for a 90-ship convoy cut cargo-carrying rate by about 20 %; waiting for a convoy averages
  half the sailing interval **[E10]**.
- Convoy against independent sailing (US coastal sample, June 1943): convoyed ships spent
  43 % of time in port (46 % of that waiting for convoys to form); independents could
  save 19 % of sea time. With losses assumed 4 %/month (convoy) and 20 %/month (independent),
  convoying paid off monthly after about 3 months and cumulatively after 6-7; for a war
  shorter than about 7 months independents carried more **[E10]**.

## 3. Escort strength

- North Atlantic wolf-pack attacks 1941-42: ships sunk per U-boat in the pack was 0.88
  with 1-4 escorts (22 attacks, mean 3.4), 0.75 with 5-9 (51 attacks, mean 6.7), 0.34 with
  10-15 (75 attacks, mean 11.1) **[E10]**. An unopposed boat's approach was estimated to sink
  about 1.2 ships; each extra escort cut about 0.075 ship (about 6 % of the boat's chance of
  getting through); complete protection estimated at about 16 escorts, each covering about 2
  mi of the night-attack perimeter, i.e. an effective detection range of about 1 mile
  against a surfaced boat at night **[E10]**.
- Early 1941 (period III): 17 attacked convoys averaged 4.2 U-boats engaged, 2.6 making effective
  attacks, 4.6 ships torpedoed (1.7 per effective attacker); 3.2 boats (76 %) were attacked by
  escorts and 0.65 (15 %) sunk **[E3]**. Typical convoy escort then: 1 destroyer, 3-4 corvettes;
  HX 133 (June 1941) was reinforced from 1 destroyer + 3 corvettes to 2 destroyers, 1 sloop,
  10 corvettes **[E3]**.
- Late 1942 - mid 1943: U-boats generally outnumbered escorts about 2:1 in a battle; ONS 5
  (May 1943): about 40 boats, a convoy of about 30 ships, escorts about 8 on average; 12 ships
  sunk on 5 May but about 24 attacks were frustrated that night, at least 5 boats sunk **[E5]**.
- Slow convoys: SC (7 kt) lost 4.6 % of ships and ON 3.2 % in Aug 1942 - Jan 1943 against
  HX (9.5 kt) 1.3 %; on northern routes Oct 1942 - May 1943 slow convoys lost 1.9 ships per
  sailing and fast ones 1.3, though sighting (68 %) and attack (41-43 %) frequencies were
  equal **[E10]**. Corvettes' speed margin over a convoy was only about 4 kt; slower convoys
  lost about 30 % more ships **[UK]**.
- Table 1 of [E10], North Atlantic, Aug 1942 - Jan 1943 (convoys sighted by a U-boat):

| Type | Convoys | Ships | Sighted | Ships sunk | % sighted | % ships sunk |
|---|---|---|---|---|---|---|
| HX (E-bound, 9.5 kt) | 23 | 923 | 8 | 12 | 35 | 1.3 |
| SC (E-bound, 7 kt) | 24 | 991 | 14 | 45 | 58 | 4.6 |
| ON (W-bound, 9.5 kt) | 24 | 897 | 11 | 29 | 46 | 3.2 |
| ONS (W-bound, 7 kt) | 23 | 836 | 11 | 31 | 48 | 3.7 |

  Averaged over Oct 1942 - May 1943 on the northern routes, 68 % of convoys were sighted and
  41-43 % attacked **[E10]**. Convoys were almost always escorted but air cover was patchy
  (below).
- By 1944 convoys were rarely found at all: about 1.5 of some 900 ships a month were sunk in North Atlantic trade convoys in Jul 1943 - May 1944 **[E6]**.

## 4. Air cover over convoys

- Days with U-boats in contact, Aug-Dec 1942 North Atlantic **[E10]**:

| | Days | Ships torpedoed | Torpedoed per day | Avg boats in contact |
|---|---|---|---|---|
| With air cover | 38 | 23 | 0.60 | 4.9 |
| Without | 43 | 75 | 1.75 | 5.5 |

  Air escort cut torpedoings to about 30 % of the rate without it. Typical cover: about 4
  sorties a day, each about 2 h with the convoy. Eight hours of cover a day was commonly
  cited as cutting losses by a third **[BW]**; the report notes 24 flying hours a day would
  have denied tracking even for the slowest convoys **[E10]**. Convoys were covered on
  somewhat under half of the days of threat, cutting overall losses by about 30 % **[E13]**.
- HX 209 (Oct 1942): US Catalinas gave close escort for 15.5 h; 9 sightings, 6 attacks; the
  convoy attack never developed **[E5]**. SC 104: 8 ships lost beyond aircraft range, 2 U-boats
  sunk the next day once aircraft arrived **[E5]**. Of 26 ships sunk within 800 mi of air bases
  in Oct 1941, none were within 400 mi **[E3]**; in Sep 1941 about 75 % of North Atlantic U-boat
  tonnage fell more than 400 mi from air bases **[E3]**. Normal Coastal Command reach about 450
  mi, exceptionally 800 mi (Liberators of one squadron) **[UK]**.
- Very-long-range aircraft: about 20 in Feb 1943, over 30 by April; HX 229/SC 122 (March
  1943): 54 sorties, 32 sightings, 21 attacks, and the pack of about 40 boats broke off on 20 March
  **[E5]**.
- Escort-carrier groups in 1943-44 killed U-boats rather than only cover: see
  `submarine-campaign-statistics.md`.

## 5. Independent ships (ch. 9)

- Boat sweep width on merchant ships: surfaced 14.5 mi by day, 9.4 mi by night (average
  12); submerged 9.8 / 4.2 (average 7). Contact range surfaced about 6 mi, submerged 3.5 mi;
  sweep rates 150 sq mi/h (10 kt surfaced) and 70 (3 kt submerged). Forcing a boat under cut
  its sweep width by about 40 % and its contacts by about half **[E9]**.
- Speed matters sharply: sinkings per million miles of track dropped steeply between about 10
  and 15 kt, with a critical speed near 14 kt; slow ships suffered about ten times the losses
  of fast ones; the fast-ship rate was explained by one submerged-attack method, slower ones
  added an extra surface-approach method. Sweep width for a very fast ship about 2 mi,
  for a very slow one about 12 mi **[E9]**. Netting ships slowed ~17 % and gave 14-kt ships
  about 3.5 times the danger, outweighing the net's benefit; for 10-kt ships it paid **[E9]**.
- Aircraft over the Gibraltar-Morocco area: contacts between boats and merchants fell
  from about 60 to about 30 a month **[E9]**. For a 10-kt ship an aircraft patrol meant
  roughly 83 % fewer sinkings **[E9]**. Denying surfaced travel by two dives a day in a 600,000
  sq mi area (aircraft sweep 1,250 sq mi/h) needed about 28,800 flying hours a month, which was
  never flown **[E9]**.
- Caribbean (about 600,000 sq mi), Jul 1942 - Feb 1943: 65 independents sunk over eight months
  with 2-9 boats present; from Jan-Feb 1943 with 1.8-3.0 boats and air patrols from Trinidad
  (about 5,000 flying h/month) no independents were sunk **[E9]**.
- Anti-torpedo nets (to 1 Jan 1944): of ships torpedoed with nets not streamed, 9 sunk, 3
  damaged, 0 undamaged; nets in use 4 sunk, 3 damaged, 3 undamaged. Sunk share 75 % vs 40 %.
  About half of torpedoings occurred with nets not rigged **[E9]**. Nets were fitted to 768
  merchant ships **[UK]**.

## 6. Surface-ship attacks (ch. 11)

- Per-attack sinking chance rose only as weapons changed. Depth charges (side/stern
  rails, 9 charges, 21 ft lethal radius): theoretical 6 %; Hedgehog (24 charges, contact
  fuzes) 28 %; Mousetrap 28 %; Squid (3 or 6 charges) 16-26 % **[E11]**. Operational per-barrage
  results, British **[E11]**:

| Period | Depth charge | Hedgehog | Squid |
|---|---|---|---|
| 1st half 1943 | 5.4 % | - | - |
| 2nd half 1943 | 4.0 | 7.5 | - |
| 1st half 1944 | 6.0 | 15.4 | - |
| 2nd half 1944 | 5.1 | 28.1 | 18.2 single / 33.3 double |
| 1st quarter 1945 | 7.0 | 23 | 62 |

  All-Allied Aug 1942 - Jun 1944: depth charge 4.0 %, Hedgehog 8.0 %; US May 1944 - May 1945:
  4.5 % and 9.9 % **[E11]**. Squid figures rest on a small sample.
- Where depth charges failed: contact is lost at the minimum range. Mean range at which
  contact was lost rose with newer sonar from 176 yd (Jul-Dec 1942) to 192, 223 and 279 yd
  (Mar 1944 - May 1945). During the blind time the boat can evade: error grows with blind time,
  the target's possible position area with its square, evasion area with its cube. Stern-
  dropped attacks had a blind time of a minute or more; ahead-thrown 15 s and up **[E11]**.
- Mean attack error (yd), training: straight-course target 0 kt 55, 3 kt 91, 5 kt 99, 7 kt
  124; evasive 5 kt 117, 7 kt 152; at sea with a highly evasive boat about 5 kt 170;
  Hedgehog on an evasive 3-kt boat 41 **[E11]**. Mean bearing error about 2° (4-5° with
  cut-on bearings); probable range error about 11 yd; depth error "very large" with US gear **[E11]**.
- Practice ahead-thrown attacks: 24 % (370 of 1,518) were on a false contact (non-submarine)
  **[E11]**.
- Sound conditions: good-fair 120 incidents, about 22-27 % successful or damaging; poor-bad 74
  incidents, 5-7 % (the printed table has mislabelled columns). Sea state: calm-slight 16
  incidents about 17-20 %; moderate 50, about 10-20 %; rough or worse 13, about 1-8 %. The
  authors call the rough-sea effect "not definite" (small samples) **[E11]**.
- Coordinated hunts (two or more ships) were 2-3 times as effective: US Atlantic/Med Jan 1943 -
  Feb 1944 independent 5 % (9 of 176) vs coordinated 17 % (3 of 18); Mar 1944 - May 1945 12 %
  (5 of 41) vs 55 % (21 of 38); Pacific 9 % (16 of 181) vs 21 % (6 of 29). Probability of regaining
  contact: single ship 0.54-0.68, coordinated 0.8-0.9 **[E11]**.
- Recontact after loss: 19 searches begun within an average 22 min were 53 % successful, 12
  begun after 90 min were 25 %; operational sweep rate about 5 sq mi/h per ship vs the
  10 assumed in theory; two ships per search **[E13]**.
- Quality of Allied attacks on boats (Atlantic/Med, % of attacks): surface craft damaged
  / sank 15/5 (Jan-Sep 1942), 25/10 (Oct 1942 - Jun 1943), 30/20 (Jul 1943 - May 1944), 35/30 (Jun 1944 on);
  aircraft 10/1 (Sep 1939 - Jun 1940), 10/2.5 (Jul 1940 - Mar 1941), 25/2.5 (Apr-Dec 1941), 20/3 (1942), 25/10, 40/25, 35/18 in the later periods **[E8]**.
- Echo-ranging vs listening-only: Japanese listening-only attacks on US submarines left 99 % without
  serious damage, echo-ranging 87 % (12 % major damage, 1 % sunk); US echo-ranging on U-boats:
  85 / 10 / 5 % in 1943, 65 / 5 / 30 % in 1944 **[E11]**.

## 7. Aircraft attacks (ch. 12)

- Attack timing: a depth bomb falls for about 5 s, during which the boat moves about half its
  length. A boat dived 15 s is hardly worth attacking; Class A attacks were on boats visible or
  submerged less than 15 s, Class B 15-30 s. The evasion area of a 500-t boat at 3-7 kt is
  small for 15 s and about 270,000 sq ft by one minute **[E12]**.
- Success by submergence, US aircraft Jul-Dec 1942 / Jan-Jul 1943 (share assessed as sunk
  or probably sunk): fully surfaced 24 % / 23 %; decks awash 0 / 20; stern or conning tower
  only 5 / 4; down 0-15 s 3 / 9; down more than 15 s 0-4 / 0 **[E12]**. Overall 5 % and 15 %.
- Depth setting: US 50-ft setting, 39 attacks, 3 % damage-or-better; 25-ft bombs
  fired in practice at 27-64 ft, averaging about 40 ft. Coastal Command had assumed a diving boat
  would be at 100 ft; operational analysis in spring 1941 (credited to E. J. Williams) found
  visible or just-dived boats were the real targets and the setting went 100 -> 50 ft (end 1941)
  -> 25 ft (summer 1942). Reported gains vary from a doubling or quadrupling of kills to
  sevenfold; lethality was still about 15 % in mid-1942 with 25 ft and Torpex **[BW][E12]**.
- Dispersion and lethal radius: round-nose US bomb scatter about 17 ft, flat-nose 7 ft; lethal
  radius 17.5 ft (350-lb TNT), 22 ft (Torpex), 25 ft (650-lb). Lethal strip about 190 ft long,
  40 ft wide. Four-bomb stick at 40 ft spacing with 120 ft range error: about 24 % kill;
  six Torpex bombs about 50 %. Training probable error 80 ft range, 30 ft line; mean error
  in photographed British attacks (43) 141 ft range, 71 ft line **[E12]**.
- Stick size, US Jul 1942 - Jul 1943: 1-3 bombs 13 % damaged-or-better, 4 bombs 21 %, 5-12 bombs
  34 % **[E12]**. Bomb-aimer practice mattered: Coastal Command crews with over 10 practice
  bombs a month got 65 % "good" results against 51 % for fewer **[E12]**.
- Rockets, British May-Dec 1943: 18 Class A attacks, 33 % kills plus 22 % damaged, against 50 %
  predicted **[E12]**. Angular-velocity bombsight (Mk III): range error 130 ft vs 180 ft
  for the eye, about 35 % more kills **[E12]**.
- Attack altitude had little effect on success (Coastal Command Jun-Nov 1943: class A
  share 46 %, 40 %, 41 % at 0-2,000, 2,000-4,000 and 4,000+ ft) but patrolling above 2,000 ft
  gave more sightings in 5-12 mi visibility (26 vs 14 per 100 sorties) **[E13]**.

## 8. Search theory and detection figures

- Sweep rates, sq mi/h **[E13]**:

| Searcher / sensor | Surfaced boat | Submerged boat |
|---|---|---|
| Aircraft, visual, good visibility | 1,250 | about 0 |
| Aircraft radar (centimetre) | 2,500 | about 0 |
| Aircraft MAD (estimate) | 25 | 15-20 |
| Aircraft sonobuoys (estimate) | 200 | 15 |
| Surface craft radar | 100 | about 0 |
| Surface craft sonar | 15 | 15 |

  Five escorts needed about 6 days to search a 100-mile square; one aircraft about 4 h for
  surfaced boats. HF/DF raised radar sweep rate against surfaced boats by 3-4 times within
  20-30 mi **[E13]**.
- Visual sweep width of aircraft for a surfaced boat under way: 3.0 mi at 500 ft in 3-mi
  visibility rising to 8 mi in 15-mi visibility; at 10,000 ft and 15-mi visibility 14 mi **[E13]**.
- Moroccan patrols: with an assumed 5-mi sweep width 191 contacts were expected and 26 occurred
  (14 %), the effective sweep width being 0.3 mi within 200 mi of base and 1.5 mi at 600-800 mi
  **[E13]**: shows how crews, weather and inattention reduce real sweep width below theory.
- Flying hours per contact (1942): East Coast visual 660, radar day 466, radar night 161;
  Trinidad visual 470, radar day 600, radar night 50 **[E13]**. Trinidad Aug 1942 - Jan 1943,
  per contact: escort flights 444 h, routine patrol 342 h, hunts 125 h **[E13]**.
- Hunts after a contact: a submerged boat at 2-3 kt stays near its position, so follow-up beats
  area patrol for the first 10-20 h. Of 18 US aircraft hunts (Mar-Oct 1943) 61 % regained
  contact, lasting 59 h on average, a recontact every 14.6 h; the continuous "gambit" circuit
  succeeded 75 % (58 flying h per recontact), exhaustion search 25 % (1,186 h per recontact)
  **[E13]**.
- Bay of Biscay, share of boat transits sighted: Jun-Sep 1942 (Leigh Light Wellingtons, meter-wave
  radar) 43 % (3,400 flying h/month, 71 transits, 30 sightings); Oct 1942 - Jan 1943 13 % (10-19 %) after
  boats fitted Metox receivers; Feb-Jul 1943 60 % (5,500 h/month, 101 transits, 61 sightings),
  peaking in May 1943 at 81 % (98 of 120 transits). Sighting rate 4 per 1,000 h in the lull, 11 per
  1,000 h later. Sightings rarely cost more than 500 flying hours each in the Bay, thousands elsewhere
  **[E13][E5]**. Even maximum submergence leaves about 13 h on the surface crossing the Bay
  (30 h surfaced at 10 kt; 125 h total at 10 % surface time) **[E13]**.
- Flying needed to sight every Bay transit: about 6,000 h/month with meter-wave radar
  (800 sq mi/h), about 1,800 with centimetre radar (2,800 sq mi/h); about 40 long-range aircraft
  **[E13]**.
- Offensive patrols pay only in a long war: a hypothetical halving of merchant losses
  needed about 50 boats at sea in equilibrium; offensive value about 40 % boat reduction over
  30+ months, about 10 % over 6 months; boats left areas where the monthly kill chance
  exceeded about 10 % **[E13]**.

## 9. German countermeasures and conditions where Allied sensors failed

- Metox (130 cm, wavelength limit): after summer 1942 the Biscay sighting rate fell to about
  10 %; Coastal Command's own radar-silence trial (Sep 1941, 528-541 flying hours each way) gave
  3 contacts without radar and 8 with it **[E14]**.
- 10-cm radar from early 1943 (immune to Metox) lifted sightings about tenfold; the Germans
  had a captured set in March 1943 but acted only about September 1943; Naxos (8-12 cm, 8-10 mi
  warning) from autumn 1943 **[E14]**. Table 3, Biscay night flying Oct 1943 - Jan 1944: of
  149 expected contacts 46 were sightings and 65 vanished (boats probably dived); about 25 % of boats
  were never detected, 44 % dived after radar contact but before sighting, 31 % sighted anyway;
  overall reduction by Naxos 25-50 %, at most 69 % **[E14]**. The Vixen attenuator hid
  a set from Naxos only at 15 mi or more **[E14]**.
- 3-cm radar (X-band) was revealed by a lost aircraft in Jan 1944; Tunis receiver in service
  late spring 1944, range about 15 mi against an aircraft at 100 ft, 40 mi or more above 1,000 ft,
  rotated about 2 rpm by hand; intermittent scanning (2-3 sweeps at 1-2 min intervals) was the tactic
  against it **[E14]**.
- Schnorchel: radar echo about one third the range of a surfaced boat; APS-15 average range
  32 mi on a surfaced boat vs 10.5 mi on a schnorchel (contact on 82 % of runs in sea states 1-2,
  55 % in 3-4); ASG 19 vs 4.1 mi (67 % / 32 %). Sweep rate fell 75-95 %. Nov 1944 - Mar 1945
  near Britain: 19,360 flying hours, 16 night sightings plus vanishings; sweep width about 0.1 mi
  (1 % of surfaced), about 0.6 mi by day. Absorber coating (about 100-150 craft fitted by end
  Mar 1945) cut range to about 15 % **[E14]**.
- Atlantic after Jul 1943: boats submerged by day ("maximum submergence"); schnorchel contacts
  exceeded half of all contacts by Dec 1944; schnorchel raised submerged speed from 2-3 to about 6 kt
  **[E7]**; surface craft sinking chance per attack about 5 % (depth charge), at least 15 %
  (Hedgehog), about 20 % (Squid) **[E7]**.

## 10. Time of day and mode of attack

- 1939-June 1940: submerged daylight attacks on independents; July 1940 - Mar 1941: night
  surface attacks on convoys. In Sep 1940 71 % of attacks in the north-western approaches
  were at night; firing ranges about 600 yd, four-torpedo salvos typical **[E2]**. An attack on HX 79 (Oct
  1940) cost 12 ships to two boats in one night **[E2]**.
- Escorts' ASDIC could not detect a boat on the surface at night inside the screen; radar
  (about 40 destroyers by Apr 1941) and later HF/DF changed this. More than half of detections
  of surfaced U-boats in 1942-43 were by radar **[E2][E5]**. About half of successful attacks in
  1942-43 went undetected by the escort **[E5]**.
- By mid-1943 boats stayed submerged by day and surface-attacked only at night; after the schnorchel
  they rarely surfaced in coastal waters **[E8][E7]**.

## Gaps and conflicts

- The report's equations and figures are images; some numbers come from garbled OCR. Examples:
  the average Atlantic U-boat life at sea is printed "82 months" (probably 8.2) **[E5]**; the exchange
  rate for period VI Atlantic text reads "i2" (probably 1/2) **[E6]**; Table 7 of ch. 11 and Table 4 of
  ch. 12 have misaligned columns **[E11][E12]**. Biscay percentages above 100 (Jun-Jul 1943) are printed in
  the source.
- Blackett's original memoranda and the "3 + N/10" rule are second-hand (search summaries);
  figures for the first OR analysis (average 32 ships, 2.5 % loss) could not be verified in a page read.
- A press statement of 1945 (search summary) gave 75,000 ships in 2,200 ocean convoys with 574
  lost (about 0.8 %, one in 131); a Canadian Navy page gave 117 convoys, 6,800 ships, 340 lost (5 %).
  The scopes differ and were not reconciled **[R]**.
- A DTIC analysis quoted early-1942 convoy attrition 5.5 % vs 14.6 % for independents; the OCR
  was poor and it was not checked. [E4] gives about 4 % vs 20 % per month.
- Morse and Kimball "Methods of Operations Research" and Koopman's "Search and Screening" were
  not readable online in this run; the inverse-cube lateral-range law and the exponential
  random-search formula (detection probability 1 - exp(-W L / A), W sweep width, L track length,
  A area) are therefore not sourced here beyond the sweep widths of [E13].
