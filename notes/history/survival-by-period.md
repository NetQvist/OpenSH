# U-boat survival by period: losses, boats at sea, loss per boat-month (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All pages accessed 2026-12-19; text paraphrased, tables re-laid out. Figures carry the tag of the page they come from; anything marked "(calc)" is my own arithmetic on those figures. |
| | [U1] uboat.net, "U-boat losses" overview: `https://uboat.net/fates/losses/` |
| | [U2] uboat.net, chart of losses per month: `https://uboat.net/fates/losses/chart.htm` |
| | [U3] uboat.net, losses of 1943 (row list): `https://uboat.net/fates/losses/1943.htm` |
| | [U4] uboat.net, "What it all came down to: Numbers": `https://uboat.net/ops/combat_strength.html` |
| | [U5] uboat.net, patrol database front page: `https://uboat.net/boats/patrols/` and `.../boats.html` |
| | [O2]-[O7] US Navy Operations Evaluation Group Report 51, "Antisubmarine Warfare in World War II", chapters 2-7 (one chapter per period), HyperWar copy: `https://www.ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-2.html` (and `ASW-3.html` ... `ASW-7.html`) |
| | [R] Roskill, "The War at Sea" vol. II, appendix K (strength table), HyperWar: `https://ibiblio.org/hyperwar/UN/UK/UK-RN-II/UK-RN-II-K.html` |
| | [B1] British Admiralty paper "U-boat Policy" (uboatarchive.net): `https://www.uboatarchive.net/British Reports/U-boatPolicy.htm` (first 100,000 characters read) |
| | [B2] B.d.U. war diary, 10-27 March 1943: `https://www.uboatarchive.net/BDU/BDUKTB30320.htm` |
| | [W1] Wikipedia, "Black May (1943)": `https://en.wikipedia.org/wiki/Black_May_(1943)` |
| | [F] "Numbers are Essential: Victory in the North Atlantic Reconsidered, March-May 1943": `https://mail.familyheritage.ca/Articles/victory1943.html` |
| | [MT] Monthly tables of U-boat losses (uboat.net yearly list pages and Roskill/Wikipedia column), `monthly-tables-uboats.md` in this folder (page pattern `https://uboat.net/fates/losses/1940.htm`; accessed 2026-12-19) |
| | [D] dubm.de, "whereabouts" statistics (seen only as a search-result summary; page itself returned an error): `https://dubm.de/whereabouts/?lang=en` |

See `uboat-damage-and-losses.md` for losses by cause and for dead/survivors per year, and
`uboat-crew-and-patrols.md` for patrol lengths of single boats. Mediterranean, Indian Ocean,
types and crews are in `survival-uboat-theatres-and-types.md`; other navies and merchant
ships in `survival-other-navies-and-convoys.md`.

## How the rates are built (read first)

Three denominators appear in the sources, and they give very different numbers:

1. **Per boat in commission / operational** (e.g. 19 lost of 409 on the books in February 1943).
   Mixes training boats and boats in port; understates the front-line hazard.
2. **Per boat-month at sea.** The Operations Evaluation Group (OEG) divides boats lost per month
   by the average number of boats at sea in the Atlantic. Its "average lifetime at sea" is the
   same figure inverted: months at sea per loss **[O2]-[O7]**.
3. **Per patrol (sortie).** Only uboat.net's patrol database holds the sortie counts (5,102
   patrols by 862 boats; 3,584 of them war patrols; 859 boats made a war patrol) **[U5]**, but it
   gives no per-month or per-year totals on its front pages. No published per-patrol loss
   rate by month was found; the tables below convert the boat-month hazard to a patrol
   figure with an assumed patrol length, flagged "(calc)".

Boat-month hazard m and probability of surviving a patrol that keeps a boat at sea for t months:
`P = (1 - m)^t` (calc). A typical Atlantic patrol including transit was 6-9 weeks (see
`uboat-crew-and-patrols.md`), so t = 2 months is used.

Losses counted differ by page: uboat.net's chart (765 boats) counts at-sea losses, harbour raids,
accidents and interned boats but not May 1945 scuttlings **[U2]**; the OEG counts only enemy
action at sea and includes Italian and Japanese boats in its worldwide totals **[O6][O7]**.

## Annual losses and boats lost per month (uboat.net chart)

| Year | Jan | Feb | Mar | Apr | May | Jun | Jul | Aug | Sep | Oct | Nov | Dec | Year |
|------|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|----:|-----:|
| 1942 | 3 | 2 | 7 | 2 | 4 | 3 | 12 | 9 | 10 | 16 | 13 | 5 | 86 |
| 1943 | 7 | 18 | 15 | 17 | 42 | 16 | 38 | 25 | 10 | 26 | 19 | 8 | 241 |
| 1944 | 14 | 22 | 24 | 21 | 23 | 24 | 23 | 32 | 20 | 9 | 7 | 15 | 234 |

All rows **[U2]**. The chart extract does not label 1939-41 months (annual totals 9, 24, 35
**[U2]**); the month-by-month values are now in `monthly-tables-uboats.md` **[MT]**: 1941's last
quarter was the first heavy one, with December 1941 at 10 boats on uboat.net's yearly page and in
Roskill's column **[MT]**. The OEG's text puts December 1941 at about 13 (Atlantic, Mediterranean and
others) **[O3]**; the two disagree by about 3 boats, plausibly from counting boats lost in
the Mediterranean or in port differently, so use 10 for the uboat.net basis and 13 only
with the OEG's scope. 1945, January to May, by the yearly pages: 13, 21, 29, 49 and 23 (135 listed)
**[MT]**; the earlier reading of the chart extract (14, 21, 29, 48, 24; 136) was an unlabelled
guess and differs by one boat in four months. Roskill's column for 1945 is 14, 21, 33, 53, 35
**[MT]**. Other pages: 1942 = 87, 1943 = 244, 1944 = 249 **[U1]**;
a row count of the 1943 list gives May = 44 and Oct = 27, with 4 entries being harbour strikings
**[U3]**. May 1943 is 41 **[U1][U4]**, 42 **[U2]**, 43 **[W1]**, 40 **[F]** depending on whether
boats lost in port, by accident or by collision are included.

### Quarterly losses (calc from the monthly table above)

| Quarter | 1942 | 1943 | 1944 |
|---------|-----:|-----:|-----:|
| Q1 | 12 | 40 | 60 |
| Q2 | 9 | 75 | 68 |
| Q3 | 31 | 73 | 75 |
| Q4 | 34 | 53 | 31 |

Share of each year's boats lost that fell in the worst quarter: 1943 Q2 31 %, 1944 Q3 32 %.
The troughs are Q1-Q2 1942 and Q4 1944; 1942's loss spike begins in July (12), when the
air patrols over Biscay and the convoy system on the US coast began to bite **[O4]**.

### Losses against boats in commission (quarterly, calc)

Boats on the books **[R]**, losses from the quarterly table; the ratio is losses ÷ average
operational boats (start and end of the quarter) and is a ceiling, since losses include
training boats:

| Quarter | Operational (start → end) | Total in commission | Lost | Lost per average operational boat |
|---------|--------------------------|--------------------:|-----:|----------------------------------:|
| Q1 1942 | 91 → 121 | 249 → 285 | 12 | 11 % |
| Q2 1942 | 121 → 140 | 285 → 331 | 9 | 7 % |
| Q3 1942 | 140 → 196 | 331 → 365 | 31 | 18 % |
| Q4 1942 | 196 → 212 | 365 → 393 | 34 | 17 % |
| Q1 1943 | 212 → 240 | 393 → 425 | 40 | 18 % |
| Q2 1943 | 240 → 207 (Jul) | 425 → 415 (Jul) | 75 | 34 % |

Strength figures **[R]**. The February 1943 B.d.U. log gives 409 boats in commission on 1 Feb and
418 on 1 March, with 229 of 411 operational on 1 March and 19 boats lost in February; 19/409 =
4.6 % of the whole fleet in one month (calc) **[B2]**. Q2 1943 stands out: the boats lost in 13 weeks
were about a third of the front line.

## Boats at sea (denominator for the hazard)

| Date / period | Boats at sea | Source |
|---------------|--------------|--------|
| Sep 1939 | 21 in the Atlantic at the outbreak; 4-5 operating at once, 10-12 by early October | **[B1]** |
| First year of war | Boats spent 45.5 % of their time at sea, about six months a year | **[B1]** |
| Jun 1941 | 48 operational boats logged 961 days at sea, about 20 days each (month) | **[B1]** |
| Sep 1940 / Sep 1941 (Atlantic) | about 7 / about 35 | **[O3]** |
| Jan 1942 → Sep 1942 (Atlantic average) | 22 → 93; period average about 57 | **[O4]** |
| 8 Aug 1942 | first day with 100 at sea (all areas) | **[U4]** |
| Oct 1942 - Jun 1943 (Atlantic) | over 100 on most days; period average 104; peak about 120 in May 1943 | **[O5]** |
| Feb 1943 (Atlantic daily average) | 116, of which 48 in operational areas, 68 on passage out and 24 returning | **[B2]** |
| 29 Apr 1943 | peak of 159 at sea (all areas) | **[U4]** |
| May 1943 | 240 operational, 118 at sea | **[W1]** |
| End of May 1943 (Atlantic) | about 85 | **[O5]** |
| Jul 1943 - May 1944 (Atlantic average) | about 61 (85 in July 1943, about 25 North Atlantic only in January 1944, about 40 in May 1944) | **[O6]** |
| Jun 1944 - Mar 1945 (Atlantic) | about 48 (Jun), 57 (Sep, peak), 30 (Oct), 24 (Nov, low), over 50 (Mar); period average 39 | **[O7]** |
| Early Jun 1944 | over 100 at sea (all areas) for 10 days, then never again | **[U4]** |

The OEG "Atlantic" at-sea figures (peak about 120) and uboat.net's all-area figure (159) differ
by theatre scope: uboat.net includes the Mediterranean and Arctic. Doenitz's planning model
assumed one third of a fleet at sea in the operational area, one third in transit and one third
in port; about 200 of 300 boats would be at sea at once **[U4]**. The February 1943 split above
(48 : 68 : 24) shows transit really was the larger share.

## Hazard per boat-month and per patrol, by OEG period

Lifetimes are the OEG's "average lifetime at sea" for Atlantic boats; the first column of hazard
is the inverse (calc); the patrol column is `(1 - m)^2` (calc, two months at sea per patrol).

| Period | Atlantic boats sunk (per month) | Atlantic at sea (avg) | Lifetime at sea | Monthly hazard m | Survive a 2-month patrol |
|--------|-----------------:|-----------------:|----------------:|----------------:|---------:|
| Sep 1939 - Jun 1940 | not given | very few | about 3 months **[O2]** | about 33 % | about 45 % |
| Jul 1940 - Mar 1941 | about 2.5 (23 in 9 months) | about 10 | about 4 months **[O2]** | about 25 % | about 56 % |
| Apr - Dec 1941 | about 3.3 (30 in 9 months) | about 30 | about 9 months **[O3]** | about 11 % | about 79 % |
| Jan - Sep 1942 | about 4.5 | about 57 | about 13 months **[O4]** | about 8 % | about 85 % |
| Oct 1942 - Jun 1943 | about 12.5 | about 104 | about 8.5 months **[O5]** | about 12 % | about 78 % |
| Jul 1943 - May 1944 | about 16 (180 in 11 months) | about 61 | about 4 months **[O6]** | about 26 % | about 55 % |
| Jun 1944 - May 1945 | not split | about 39 | about 3 months **[O7]** | about 33 % | about 45 % |

OEG counts of boats sunk: 23 Atlantic boats in period 2 **[O2]**, 30 in the Atlantic (22 German, 8
Italian) from April to December 1941 **[O3]**, 40 in the Atlantic in January-September 1942 **[O4]**,
180 in the Atlantic from July 1943 to May 1944 **[O6]**. The OEG's own 1941 summary also quotes
"about 3 % of boats at sea per month" **[O3]**, which does not agree with its nine-month
lifetime (3 % would give a lifetime near 33 months); the nine-month figure matches 30 losses
over 9 months among about 30 at sea. Treat the 3 % as a transcription or definition slip (see Gaps).

Reading the table: the long 1942 lifetime (13 months at sea, roughly 6-7 patrols) is the
"happy time" for the boats; by July 1943 - May 1944 a boat at sea lasted about four months, fewer
than two patrols (calc). The OEG ties the later fall to aircraft, which took 52 % of the 234
boats destroyed in July 1943 - May 1944 (surface ships 34 %, aircraft with ships 9 %, Allied
submarines 5 %) **[O6]**.

### Hot months: boats lost per boat at sea (calc)

Worldwide boats sunk by the OEG's count divided by the Atlantic average at sea; the ratio is
a ceiling because worldwide sinkings include Mediterranean, Italian and Japanese boats **[O6][O7]**.

| Month | Boats sunk (OEG) | Atlantic at sea | Ratio |
|-------|-----------------:|----------------:|------:|
| May 1943 | 44 (38 in the Atlantic) **[O5]** | about 118-120 **[W1][O5]** | 32 % (Atlantic only); 24 % if 159 **[U4]** |
| Jun 1943 | 19 **[O5]** | about 85 at end of May, about 20 in the NW Atlantic **[O5]** | about 22 % |
| Jul 1943 | 46 (37 Atlantic) **[O6]** | 85 **[O6]** | 44 % (Atlantic only) |
| Aug 1943 | 25 **[O6]** | about 60 | about 42 % |
| Sep 1943 | 10 **[O6]** | about 50 | 20 % |
| Oct 1943 | 27 (22 Atlantic zones) **[O6]** | about 75 | 29-36 % |
| Dec 1943 | 7 **[O6]** | about 60 | 12 % |
| Feb 1944 | 22 **[O6]** | about 60 | 37 % |
| Apr 1944 | 16 **[O6]** | about 50 | 32 % |
| May 1944 | 29 **[O6]** | about 40 | about 70 % (many in the Mediterranean and in port raids) |
| Jun 1944 | 28 **[O7]** | about 48 | 58 % |
| Sep 1944 | 21 **[O7]** | 57 | 37 % |
| Oct 1944 | 9 **[O7]** | about 30 | 30 % |
| Nov 1944 | 10 **[O7]** | 24 | 42 % |
| Mar 1945 | 19 **[O7]** | over 50 | under 38 % |

The lowest points (September 1943, December 1943) are months with few boats at sea; Doenitz
changed tactics after the May 1943 losses (my reading); the worst rates
come in months when large numbers were at sea at once (May 1943, July 1943) or crossed Biscay
(June 1944 Channel sorties).

## The May 1943 collapse in numbers

- 240 operational boats, 118 at sea; 43 lost (Wikipedia, which also calls this "a quarter of
  operational strength", though 43/240 = 18 %; the 25 % may use a different base) **[W1]**.
- Losses per month before: average 14 in January-April 1943; 40 in May (32 in the North Atlantic;
  20 in transatlantic convoy battles) **[F]**; chart numbers 7, 18, 15, 17 then 42 **[U2]**.
- Cause split of the 43: surface ships 12, shore-based aircraft 14, ship-based aircraft 2,
  ships plus shore aircraft 4, ships plus carrier aircraft 1, submarine 1, collision 2,
  other 1, missing 3, port bombing 3 **[W1]**. 18 in Atlantic convoy battles, 14 to air patrols
  (6 in Biscay) **[W1]**.
- Exchange: ONS 5 cost 13 merchant ships and 6 U-boats **[W1]** (the same figure is given as 7 U-boats lost
  for 13 ships **[F]**); excluding ONS 5, 6 merchant ships lost for 13 U-boats **[F]**.
  The next three convoys: 7 ships, 7 boats. SC 130: 5 boats, no ships **[W1]**.
- Allied merchant loss (all causes) fell from 120 ships / 693,000 long tons in March to 64 / 345,000
  in April and 58 / 299,000 in May (Atlantic 134,000) **[W1]**; the OEG's U-boat-only values are 107 /
  627,000 GRT, 56 / 328,000 and 50 / 265,000 **[O5]**.
- Boats lost per boat at sea in May: about one in three (calc above).

## First patrols and number of patrols before loss

- Of 863 boats that fought a combat patrol, 210 were lost on their first one (24 %, calc
  from a page seen only as a summary) **[D]**. No source found splits that by year.
- Of those 863 boats, 462 sank at least one ship; 307 of them sank one to five; only 38 sank
  twenty or more **[D]**. So more than 400 of the 863 sank nothing (calc: 863 - 462 = 401).
- Mean patrols per boat: 3,584 war patrols over 859 boats = 4.2 patrols per boat (calc)
  **[U5]**. The patrol count of the 5,102 total includes training and transfer voyages.
- Boats commissioned late fared worst because the hazard per patrol in 1943-45 was 2-4 times that of
  1941-42: from the table above a boat first at sea in mid-1943 expected about 4 months at sea
  (about 2 patrols), against about 13 months for one starting in early 1942 (calc from **[O4][O6]**).
  Single-boat examples: a boat lost on its seventh patrol with crew averaging four patrols
  (U-135 interrogation, from a search summary) and U-302 lost on its eighth in April 1944 (search
  summary of its Wikipedia page).
- Patrols by Atlantic boats fell from 41 in January 1944 to 10 in May 1944 as Doenitz held boats
  for the expected invasion (search summary of the OEG chapter; the page text I read did not
  state patrols per month) **[O7]**.

## Biscay transit hazard

- In 1942, Coastal Command flew about 3,400 hours a month over the Bay of Biscay between June and
  September, with about 30 sightings a month (9 per 1,000 flying hours) and 23 attacks a month; 43 %
  of transits were sighted and 5 boats were destroyed **[O4]**.
- The B.d.U. log counted 14 boats lost to air attack in Biscay between 1 July 1942 and 23 March
  1943, 5 of them between 1 February and 23 March 1943 **[B2]**.
- 1943: 6 boats lost in Biscay in May 1943 (of the 14 lost to air patrols) **[W1]**; July 1943 was the
  worst month, with 14 boats sunk in the Biscay-Channel area and 6 more off Gibraltar-Morocco (search summary of the OEG chapter 6) **[O6]**; Coastal Command
  achieved only about one kill a month in Biscay from August to December 1943, against a long-run
  efficiency measure of 9 to 4 **[O6]**.
- Per-attack results: aircraft 25 % of attacks sank the boat and 40 % did some damage (Jul 1943 -
  May 1944); surface craft 20 % sank and 30 % damaged; an average depth-charge pattern had about
  a 6 % chance of a kill, a Hedgehog pattern about 11 % **[O6]**. Earlier: 1941 surface-craft attacks
  about one in three damaged, one in seven sunk **[O3]**; 1942 US surface attacks 4 % sunk, aircraft
  about 2 %, Coastal Command about 4 % **[O4]**; June 1944 - May 1945 aircraft 18 % sunk, 35 % damaged
  **[O7]**.

## Gaps and conflicts

- Boats at sea differ by scope: OEG Atlantic average about 104 for October 1942 - June 1943
  with a peak about 120 **[O5]**; uboat.net's 159 on 29 April 1943 **[U4]**; B.d.U. 116 for
  February **[B2]**. I used the Atlantic basis where I divided Atlantic losses.
- No source read gives losses per sortie by month. The per-patrol column is derived with an
  assumed two months at sea per patrol; uboat.net's patrol database holds the data to do it
  properly (5,102 patrols) but its front pages give no per-month totals **[U5]**.
- The "210 first-patrol losses of 863" number comes from a search summary of a small-site
  page that I could not open; verify before using.
- The OEG's 1941 "3 % per month" conflicts with its own nine-month lifetime **[O3]**; the OCR of
  its other tables has garbled fractions (the 13 months of period 4 is stated as 13 and is
  consistent with 4.5 losses on 57 at sea).
- Month-level 1939-41 losses and the 1945 monthly values: closed by `monthly-tables-uboats.md`
  (yearly pages, 69 months). Remaining conflict: December 1941 is 10 (uboat.net, Roskill) against
  about 13 (OEG text); the chart total for 1945 (136) against the yearly pages (135) is not
  traced **[MT][O3]**.
- OEG figures include Japanese and Italian boats in worldwide totals; the Atlantic figures
  are the most reliable for a German hazard rate.
