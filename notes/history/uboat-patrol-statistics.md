# U-boat patrol statistics (length, time at sea, turnaround, boats at sea)

| Field | Value |
|-------|-------|
| **Status** | Historical reference |
| **Topic** | How long U-boat patrols lasted by year and type, how much of a boat's life was spent at sea and in port, how many boats were at sea or on station by month, and the transit-versus-station split |
| **Provenance** | All accessed 2026-12-19. **[BK]** F.d.U./B.d.U. War Log (KTB), U.S. Office of Naval Intelligence translation, hosted at U-boat Archive, pages `https://uboatarchive.net/BDU/BDUKTB<PG number>.htm`; the PG number is quoted with each figure (PG30302 = 1-15 Jan 1942, PG30362 = Dec 1944 and Jan 1945). Primary document. **[UN]** uboat.net per-boat patrol tables `https://uboat.net/boats/patrols/u<number>.htm` and boat pages `https://uboat.net/boats/u<number>.htm` (departure, arrival, days, type). Secondary compilation. **[C]** our own calculation from the **[UN]** tables, method given below. **[CE]** British Admiralty "Interrogation of U-Boat Survivors, Cumulative Edition", chapters V, VII, VIII, IX, `https://uboatarchive.net/British%20Reports/CumulativeEdition.htm` (wartime, March 1944 state). **[U5]** U-505 KTB, 7th war cruise (captured, OP-20-G translation), `https://uboatarchive.net/U-505A/U-505KTB.htm`. **[CS]** uboat.net "What it all came down to: Numbers", `https://uboat.net/ops/combat_strength.html`. **[OEG]** OEG Report 51 chapters 1-7, `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-<n>.html`. Strength of each figure: primary document (**[BK]**, **[CE]**, **[U5]**), secondary compilation (**[UN]**, **[CS]**), or our calculation (**[C]**). Text in our own words. |

For handling, diving and fuel figures see `uboat-reliability-and-handling-figures.md` and
`uboat-fuel-and-supply-figures.md`. For losses by period see `survival-by-period.md`.

## 1. Patrol length from the uboat.net tables [C]

**Method.** Every boat numbered U-1 to U-1249 was read (836 boats with at least one war patrol,
3,459 patrols). A war patrol is a table row marked as one by the site. Rows the site shows as
split legs of one patrol (a call at a port for quick repairs) were added together; days are the
site's "days" column (days at sea during the patrol, in-port days between legs excluded). The
type came from the boat page. "Year" is the year of departure. The tables are the site's own
research and end where its authors' sources end, so the set is a sample of the whole force, not a
census, and survivors of many patrols weigh more than boats lost early (one patrol each).

Patrols counted in all years, by departure year (days at sea; median and quartiles):

| Year | Patrols | Mean | Median | Q1 / Q3 | Share 10 days or less | Share 60 days or more | 100 days or more |
|------|--------:|-----:|-------:|--------:|---------:|---------:|--------:|
| 1939 | 138 | 16.6 | 13.5 | 7 / 26 | 36% | 0% | 0 |
| 1940 | 254 | 18.6 | 17 | 10 / 26 | 28% | 1% | 0 |
| 1941 | 370 | 27.5 | 27.5 | 12 / 38 | 22% | 5% | 4 |
| 1942 | 824 | 37.0 | 33 | 13 / 56 | 22% | 21% | 22 |
| 1943 | 906 | 33.5 | 29 | 7 / 49 | 29% | 17% | 30 |
| 1944 | 797 | 19.5 | 8 | 3 / 26 | 55% | 8% | 22 |
| 1945 | 170 | 15.9 | 7.5 | 4 / 22 | 58% | 3% | 1 |

The 1944-45 medians are dragged down by many short sorties (Norway and Baltic transfers, invasion
area, snorkel trials) that the site also counts as war patrols. The same table with only patrols of
15 days or more (ocean patrols and Mediterranean/Arctic ones) is the better guide to "a patrol":

| Year | All types, mean / median (n) | Type VIIC | Type IXC | Type IXA/B | Type VIIB | Type II |
|------|------------------|-----------|-----------|-----------|-----------|--------|
| 1939 | 27 / 26 (66) | - | - | 33 / 31 (12) | 29 / 29 (12) | 19 / 19 (25) |
| 1940 | 26 / 24 (145) | 28 / 26 (5) | - | 34 / 33 (31) | 27 / 24 (33) | 21 / 20 (55) |
| 1941 | 36 / 33 (266) | 33 / 33 (155) | 50 / 46 (18) | 46 / 40 (44) | 31 / 31 (35) | 22 / 21 (14) |
| 1942 | 49 / 47 (587) | 41 / 39 (402) | 74 / 71 (107) | 63 / 61 (24) | 47 / 47 (17) | - |
| 1943 | 48 / 41 (596) | 43 / 40 (424) | 67 / 63 (89) | 55 / 48 (14) | 45 / 52 (9) | 29 / 29 (26) |
| 1944 | 42 / 30 (313) | 34 / 29 (226) | 84 / 96 (42) | - | - | 28 / 27 (19) |
| 1945 | 36 / 32 (56) | 35 / 30 (51) | - | - | - | - |

- Whole-career mean days per patrol entry (all lengths): VIIC 24.3 (median 19, n = 2,274); VIIB
  25.5 (23); VIIA 23.7 (26); IXC (incl. IXC/40) 48.4 (43.5, n = 396); IXA/B 38.4 (34); IXD2/D1
  68.3 (45, n = 41; the long end is 150-225 days); Type II 15.5 (14, n = 286; range 3-38);
  Type XIV supply boats 37.4 (41, n = 39); Type XB minelayers 24.6 (17, n = 20) **[C]**.
- Longest patrols in the tables: U-196 (IXD2) 225 days from March 1943, Kiel to Bordeaux; U-181
  206 days; U-198 200 days; U-177 184 days; U-188 (IXC/40) 171 days, Penang to Bordeaux in 1944
  **[UN]**.
- Mean number of war patrols per boat that made any: 4.1 (median 3). The most patrols made by one
  boat are 20 (U-19, Type IIB; and U-565, VIIC), 19 (U-9, U-24, IIB; U-371, VIIC), 17 (U-81, U-453,
  VIIC) **[C]**.
- The patrol shape changed with the war. In 1941 the typical VIIC patrol was one month (33 days);
  the 1942 and 1943 peak was about six weeks (41-43 days) for the VIIC and ten weeks (about 70
  days) for the IXC, then fell again in 1944 for the VII as snorkel boats did a lot of short
  inshore patrols and shuttle transfers **[C]**.
- The British interrogation summary of early 1944 gave averages of 7-8 weeks (about 49-56 days)
  for 500-ton boats and 10 weeks for 750-ton boats in the Atlantic; 3-6 weeks in the Arctic;
  about 3 weeks in the Mediterranean; about 2 weeks in the Black Sea; 5-6 weeks for 1,600-ton
  supply boats in the North Atlantic and 10 weeks in the South Atlantic; patrols over 120 days
  were heard of for 740-ton boats **[CE]** ch. VII. Those are a little above the 1942-43 means
  above.
- The patrol records at the site split many patrols at Norwegian ports. Only 4.9% of patrols have
  more than one leg (3,289 one-leg, 133 two, 18 three, 9 four, 6 five) **[C]**.

### Examples from KTB-era boats with every patrol listed [UN]

| Boat | Days at sea per patrol (departure year) |
|------|------------------------------------------|
| U-96 (VIIC) | 1940-41: 26, 14, 30, 41, 21, 42, 41; 1942: 52, 70, 43, 45 (total 425 days) |
| U-441 (VIIC, Brest) | 1942: 11 + 38 (one patrol in two legs), 5, 41; 1943: 44, 4, 6, 23; 1944: 57, 8, 25 (262 days, 265 overall) |

## 2. Time in port between patrols [C], [CE], [BK]

**Turnaround** here = days from arriving back (end of the last leg) to the next departure of the
same boat, as listed by the site. It includes leave, docking, refit and any wait for a berth or
for crew.

| Arrival year | Turnarounds (n) | Mean | Median | Q1 / Q3 | After patrols of 15 days or more: mean / median |
|--------------|----------------:|-----:|-------:|--------:|-----------:|
| 1939 | 122 | 36 | 23.5 | 9 / 49 | 42 / 29 |
| 1940 | 200 | 27 | 19 | 10 / 35 | 29 / 23.5 |
| 1941 | 299 | 36 | 31 | 21 / 46 | 32 / 29 |
| 1942 | 667 | 41 | 35 | 23 / 51 | 36 / 33 |
| 1943 | 682 | 52 | 44 | 30 / 65 | 47 / 43 |
| 1944 | 563 | 50 | 41 | 13 / 75 | 38 / 29 |
| 1945 | 56 | 30 | 25 | 6 / 48 | 28 / 27 |

(Gaps over 200 days left out as long refits, conversions or school service.)

- By type, after patrols of 15 days or more: VIIC mean 37.8 / median 34 days (n = 1,034); IXC 45.9
  / 42 (n = 193); IXA/B 43.8 / 39; VIIB 37.8 / 33; Type II 27.8 / 21; VIIA 37.6 / 36 **[C]**.
- Type VIIC and IXC by year, after patrols of 15 days or more (mean / median): VIIC 1941 32 / 29;
  1942 35 / 32; 1943 45 / 40; 1944 36 / 25; 1945 28 / 27. IXC 1941 33 / 35; 1942 36 / 36; 1943
  54 / 50; 1944 54 / 51 **[C]**.
- Turnaround grew with the length of the patrol just made: after 15-30 days mean 28 (median 21);
  30-45 days 38 (34); 45-60 days 43 (38); 60-90 days 49 (45); over 90 days 61 (56) **[C]**.
- British summary, March 1944: boats in the French Atlantic bases normally spent 20 days to six
  weeks in port, depending on the length of the patrol, damage and new gear to fit; Mediterranean
  bases rather shorter, small repairs at Salamis, La Spezia and Toulon sometimes leaving the boat
  only a few days; one watch sent on about 14 days' leave after every patrol; boats rarely went
  back to Germany for overhaul, a few after about two years **[CE]** ch. VII-VIII.
- Overhaul routine at base **[CE]** ch. VIII: unship and overhaul torpedoes and tubes, unship and
  overhaul periscopes, scrape and paint the hull, withdraw one piston per engine for inspection
  and grind all valves. Before sailing: basin trials, dummy torpedo firing, local engine and diving
  trials, trimming tests, compasses swung, stores and torpedoes embarked, gun range, medical
  examination.
- Dockyard labour limits were stated by B.d.U. In the first half of 1942 the ratio of time in
  port to time at sea was about 60:40, "a condition resulting from adequate shipyard capacity in the
  Western yards" **[BK]** PG30309A (1-15 July 1942). For the Atlantic as a whole in 1942 B.d.U. also
  used 50:50 as a ratio "more favourable to time at sea" **[BK]** PG30314A (1-15 Dec 1942). A
  March 1942 report gave 60 boats at sea to 51 in port against a "desirable" 74 to 37, the shortfall
  put down to limited Mediterranean dock capacity **[BK]** PG30305A.
- In June 1942 B.d.U. wrote that for the first time boats stayed in port no longer than needed for
  crew recuperation, and that this explained the large number at sea in May; but the dockyard
  labour for 71 boats under repair had in fact only to deal with an average of 25, so port times
  would lengthen as new boats arrived. Of 138 recently commissioned front boats, 63 were still at home
  four months after commissioning; with enough labour, outstanding work would take 2-3 weeks and
  boats could be operational at most 3.5 months after commissioning **[BK]** PG30308B.
- The big shift came in 1944. The B.d.U. assessment of 13 January 1945 states that in 1942 the average
  ratio of time at sea to time in port was 60:40 and that "now" it was reversed, 37:63 in December
  1944. Its table for a single boat over 100 days: August 1942 60 at sea, 40 in the operational area;
  December 1944 37 at sea, 9 in the operational area **[BK]** PG30362 (see conflicts at the end). Reasons given: loss of five of the best Atlantic yards in the west, 7,400
  skilled yard workers not returned from France (most used as infantry in the Biscay fortresses),
  repair backlog in Germany and Norway, so that returning boats waited for a berth. B.d.U. said
  that cruising speed and time on station could not be changed, only time in port.
- Share of calendar time at sea, from the site's tables **[C]** (boats counted only for years
  in which the boat's patrol record spans at least 150 days; this favours survivors): all boats
  1940 36%, 1941 41%, 1942 47%, 1943 43%, 1944 33%; Type VIIC 1941 44%, 1942 43%, 1943 40%, 1944 29%;
  IXC 1942 70%, 1943 53%, 1944 48%. This is higher than the B.d.U. fleet-wide figure for 1942 (40%)
  because boats lost on early patrols and boats under long refit or school service are not in the
  denominator.

## 3. Boats at sea and on station, month by month (B.d.U. monthly reports) [BK]

B.d.U. put a short paragraph in each monthly summary: the daily average number of Atlantic boats at
sea, of which in the operational area, on passage (outward and return together) and of those
returning. Mediterranean, Arctic and Baltic boats are excluded. Figures as printed (the entry for
a month appears in the first KTB file of the following month):

| Month | Daily average at sea | In operational area | On passage (incl. returning) | Returning | Station share of boats at sea (our division) | KTB page |
|-------|------:|------:|------:|------:|------:|------|
| Dec 1941 | 14.3 | - | - | 5.5 | - | PG30302 |
| Jan 1942 | 41.5 | - | - | 6.4 | - | PG30304A |
| Feb 1942 | 50 | 13.8 | - | 13.6 | 28% | PG30305A |
| Mar 1942 | 47.7 | 9 | 34.7 | 20.3 | 19% | PG30306A |
| Apr 1942 | 48.8 | 9.9 | 38.5 | 9.4 | 20% | PG30307A |
| May 1942 | 61.1 | 18 | 42 | 14.8 | 29% | PG30308A |
| Jun 1942 | 59.2 | 18.7 | 43.3 | 19.7 | 32% | PG30309A |
| Jul 1942 | 69.6 | 21.7 | 48.2 | 12.3 | 31% | PG30310A |
| Aug 1942 | 86.4 | 30.9 | 55.5 | 17.5 | 36% | PG30311 |
| Sep 1942 | 99.7 | 37.6 | 60.2 | 22.1 | 38% | PG30312A |
| Oct 1942 | 105.4 | 44.7 | 60.6 | 21.3 | 42% | PG30313A |
| Nov 1942 | 94.9 | 38.2 | 56.7 | 24.5 | 40% | PG30314A |
| Dec 1942 | 97.2 | 38.6 | 58.6 | 25.2 | 40% | PG30315 |
| Jan 1943 | 91.5 | 42.3 | 49.0 | 16.4 | 46% | PG30317 |
| Feb 1943 | 116 | 48 | 68 | 24.3 | 41% | PG30320 |
| Mar 1943 | 116 | 49 | 67 | 28.5 | 42% | PG30321 |
| Apr 1943 | 111 | 35 | 76 | 29 | 32% | PG30323 |
| May 1943 | 118 | 42 | 76 | 26 | 36% | PG30325 |
| Jun 1943 | 86 | 27 | 59 | 13 | 31% | PG30327 |
| Jul 1943 | 84 | 34 | 50 | 14 | 40% | PG30329 |
| Aug 1943 | 59 | 10 | 49 | 30 | 17% | PG30331 |
| Sep 1943 | 60 | 9.5 | 50.5 | 12.5 | 16% | PG30333 |
| Oct 1943 | 86 | 21 | 65 | 14 | 24% | PG30334 |
| Nov 1943 | 78 | 32 | 46 | 19 | 41% | PG30336 |
| Dec 1943 | 67 | 31 | 36 | 14 | 46% | PG30338 |
| Jan 1944 | 66 | 26 | 40 | 14 | 39% | PG30340 |
| Feb 1944 | 68 | 31 | 37 | 13 | 46% | PG30342 |
| Mar 1944 | 68 | 24 | 44 | 11 | 35% | PG30344 |
| Apr 1944 | 57 | 16 | 41 | 19 | 28% | PG30346 |
| May 1944 | 43 | 8 | 35 | 8 | 19% | PG30348 |
| Jun 1944 | 47 | 10 | 37 | 8 | 21% | PG30350 |
| Jul 1944 | 34 | 13 | 21 | 7 | 38% | PG30352 |
| Sep 1944 | 68 | 16 | 49 | 32 | 24% | PG30357 |
| Oct 1944 | 45 | 7 | 39 | 21 | 16% | PG30358 |
| Dec 1944 | 51 | 17 | 34 | 10 | 33% | PG30361 |

- Months not found with this table: Aug and Nov 1944, Jan 1945 onward. The Sep 1944 row is as
  printed (16 + 49 does not make 68; a typing or counting slip in the original). March 1942's
  "34.7 on the way out, 20.3 on return" reads as a mix of outward and return, the other months as
  passage including returning.
- Boats on active service by theatre on 1 Aug 1942: Atlantic 113, Mediterranean 16, Norway area 23
  (152) **[BK]** PG30310A; peaks of "on active service" 1 Dec 1942 Atlantic 154 (plus two foreign
  boats), 1 Mar 1943 Atlantic 193, 1 May 1943 Atlantic 207, 1 Jun 1943 183 **[BK]** PG30314A, PG30320,
  PG30325.
- Rough shape: the share of Atlantic boats at sea that were in the operational area climbed from
  about 20% (spring 1942) to 40-46% (late 1942 to spring 1943), fell to 16-24% in August-October
  1943 and again in the snorkel-era months of 1944 (16-21%), and rose when boats were routed to
  inshore areas close to base (38% in July 1944).
- Dönitz's own planning ratio (about 300 boats): about 100 under repair, rest or working up, about
  100 in transit and about 100 in the combat areas; about 200 at sea at any time **[CS]**. Boats at sea
  first passed 100 on 8 August 1942, peaked at 159 on 29 April 1943 (all areas), and in early June
  1944 fell below 90 for good **[CS]**. (Compare the Atlantic-only figures above.)
- Atlantic boats lost in December 1944: three, 8% of the boats at sea; "in the worst period" up to
  44% of the boats at sea were lost in a month; 25.5% in summer 1944 **[BK]** PG30362.
- Sinkings per boat per day at sea, B.d.U. calculation: Jan 1942 209 GRT, Feb 378, Mar 409, Apr
  412 **[BK]** PG30306B, PG30309A; "about 200 tons per boat per day" over the month before Nov 1942
  **[BK]** PG30313A; August 1942 about 200 GRT per boat-day against about 80 GRT in December 1944;
  August 1942 33 boats on station sank 300,000 GRT, December 1944 11 boats on station 100,000 GRT
  **[BK]** PG30362.

## 4. Transit versus station [BK], [CE], [U5], [C]

- Outward passage in the first winter of the war: about 7 days from the German bight to the
  operation area off Scotland was the planning figure in January 1940 **[BK]** PG30255. Up to the spring
  of 1942 boats from the bases reached 18 deg W in 3-5 days **[BK]** PG30342.
- After the Biscay air offensive: boats that reached 18 deg W in 3-5 days until spring 1942 now needed
  10-12 days at an average of 60 miles a day; outward plus return passage together became as long as
  a whole 1941 patrol. Passing Biscay meant 20-22 hours a day submerged **[BK]** PG30342 (15 Mar
  1944 file). A November 1943 B.d.U. report gave 19 days to reach grid BC 35 and 16 days to AK 85
  when forced to run submerged by day, and noted that two cubic metres of fuel a day buy a day's run of
  90-100 miles against 140-150 miles formerly **[BK]** PG30334.
- What counted as "the operations area" changed: in 1942 a boat was in it as soon as it passed the
  Iceland-Shetland line or the outer Bay of Biscay, and could cover hundreds of miles on the surface
  after a contact report; by December 1944 only boats in enemy coastal waters with concentrated
  traffic were. Boats of that time made only about 60 miles a day submerged (new types were expected
  to make 100-110) **[BK]** PG30362.
- Normal passage Brest to Norway about 30 days (a boat that took longer was feared lost, Sep-Oct
  1944) **[BK]** PG30357; Brest to Le Verdon in the Bay 11 days for one snorkel boat after the
  invasion **[BK]** PG30353; Brest to the Channel supply task at least 6 days, La Pallice about 10
  days **[BK]** PG30349; return transit for U-1018 73 days at sea in April 1945, U-1172 70 days
  **[BK]** OKM-1SKL-APR45A, OKM-1SKL-MAR45; boat U-971 33 days at sea in the Channel area given leave
  to return at discretion **[BK]** PG30350; one boat at the end of the war reported only 4 days in the
  operational area (U-1009, January 1945) **[BK]** OKM-1SKL-JAN45; snorkel boats off Brest July-
  August 1944: sea time limited by battery capacity to 16 days (8 boats) and 4 days (2 boats off
  Lorient) **[BK]** PG30355.
- Speed on passage **[CE]** ch. IX: slow speed about 6 knots on passage once clear of the Bay,
  usually on one diesel or diesel-electric to save fuel.
- Worked example, U-505 (IXC), 7th war cruise **[U5]**: left Lorient 20 Dec 1943 and was back the
  next day because the first deep-dive test showed a leak at a faulty welded joint where the
  hydrophone-array cables enter the hull; in dock until 25 Dec; sailed again, more deep-dive tests,
  a diesel fire on 26 Dec put out in 11 minutes, and arrived at Brest on 2 Jan 1944 after a fire in
  an electric motor caused by an inrush of water (651 nautical miles surfaced and 214 submerged on
  the leg, 10 days); refit at Brest 2 Jan to 16 Mar 1944 (74 days); sailed 16 Mar; entered its
  assigned area off Freetown on 24 Apr, 39 days out, having covered 2,433 nautical miles surfaced and
  911 submerged (about 86 a day, 3.6 knots average); left the area on 23 May, "61 days at sea",
  needing "35-40 days" for the return passage, with 91 cubic metres of fuel left; run up to 3 June
  5,936 nautical miles surfaced and 1,909 submerged (7,845 in all); captured 4 June, day 80 of
  the cruise. About 30 days (24 Apr-23 May) were in the operational area. Near the African coast it
  was forced down by radar-warning contacts (Naxos) several times a night, and a loose propeller
  fairing made the port screw noisy at low revolutions until shaken free by running astern at high
  speed on 22-23 April.
- Fuel stated for the return in B.d.U. planning: for Trinidad boats in June 1942 the return was to
  begin with 40 cubic metres of fuel because a tanker would meet them **[BK]** PG30308A; for boats
  working off Freetown in July 1943 the plan was to arrive with 80-90 cubic metres, use about 60 in
  the area and start the return with about 20 **[BK]** PG30327, PG30328.

## 5. Gaps and conflicts

- **Sea-to-port ratio.** B.d.U. said in July 1942 that the ratio of time in port to time at sea
  "approximates 60:40" (PG30309A, 60 in port), said in December 1942 that 50:50 was the Atlantic
  average (PG30314A), and said in January 1945 that the 1942 ratio of time at sea to time in port
  was 60:40, with 60 at sea in the August 1942 line of its own table (PG30362). These contradict
  one another on which side the 60 sits. The monthly boat counts agree with the first two: 69.6
  boats at sea daily in July 1942 out of 140-152 on active service (all theatres) is about
  46-50%, and our tables give 47% for 1942. Use 40-50% at sea for 1942 and 33-40% for 1944. The "40
  of 60 days in the operational area" line (PG30362) also exceeds the monthly boat counts (36% of
  boats at sea in August 1942), so it is probably a best-case VIIC cycle.
- **[C] sample bias.** The uboat.net tables cover patrols for every boat but our turnaround measure
  starts with a boat's second patrol and our time-at-sea share needs boats living at least 150 days
  in the year; both exclude boats lost early.
- **Split patrols.** The site may give a patrol as one or several rows; our merge uses its own
  marking and could join two real patrols or split one.
- The B.d.U. monthly tables for August and November 1944 and for 1945 were not found.
- The "average life at sea" series (three months in 1942-43, nine months in autumn 1942) is in OEG
  Report 51 **[OEG]** and is in `survival-by-period.md`; not repeated here.
- No source found for time spent *waiting* for dockyard berths before 1944 other than the quoted
  B.d.U. text, and no per-flotilla (Lorient versus Brest versus Norway) turnaround table; the
  per-base turnarounds could be calculated from the same patrol tables but were not.
