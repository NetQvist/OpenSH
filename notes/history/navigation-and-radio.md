# Navigation, grid squares and radio practice (history)

| | |
|-|-|
| **Status** | Historical reference; not knowledge about the original |
| **Provenance** | Each source was opened and read on 2026-12-12 (ADR 0012); text paraphrased, tag **[X]** on every figure. |
| | **[W-GRID]** Wikipedia, "German Naval Grid System", `https://en.wikipedia.org/wiki/German_Naval_Grid_System` (accessed 2026-12-12). The page itself is flagged as thinly cited. |
| | **[UA-NAV]** uboatarchive.net, KTB notes on navigation, `https://www.uboatarchive.net/KTB/KTBNotesNavigation.htm` (accessed 2026-12-12) |
| | **[UA-WX]** uboatarchive.net, KTB notes on weather (also covers time keeping), `https://uboatarchive.net/KTB/KTBNotesWeather.htm` (accessed 2026-12-12) |
| | **[UA-84]** uboatarchive.net, BdU Current Order No. 84 (D/F danger), `https://uboatarchive.net/BDU/BDUOrder84.htm` (accessed 2026-12-12) |
| | **[HW-8]** HyperWar, US Navy study "Battle of the Atlantic IV", chapter VIII (U-boat communications), `https://www.ibiblio.org/hyperwar/ETO/Ultra/SRH-025/SRH025-8.html` (accessed 2026-12-12) |
| | **[HW-7]** HyperWar, same study, chapter VII (navigation measures, 1944-45), `https://www.ibiblio.org/hyperwar/ETO/Ultra/SRH-025/SRH025-7.html` (accessed 2026-12-12) |
| | **[UB-DF]** uboat.net, "Radio direction finders of German U-boats in WWII", `https://uboat.net/articles/id/51` (accessed 2026-12-12) |
| | **[UB-WP]** uboat.net, wolfpack list `https://uboat.net/ops/wolfpacks/` and overview `https://uboat.net/ops/wolfpacks/overview.htm` (accessed 2026-12-12) |
| | **[W-WOLF]** Wikipedia, "Wolfpack (naval tactic)", `https://en.wikipedia.org/wiki/Wolfpack_(naval_tactic)` (accessed 2026-12-12) |
| | **[W-KS]** Wikipedia, "Kurzsignale", `https://en.wikipedia.org/wiki/Kurzsignale` (accessed 2026-12-12) |
| | **[W-HFDF]** Wikipedia, "High-frequency direction finding", `https://en.wikipedia.org/wiki/High-frequency_direction_finding` (accessed 2026-12-12) |
| | **[NH-HFDF]** naval-history.net, Royal Navy HF/DF technical page, `https://naval-history.net/xGM-Tech-HFDF.htm` (accessed 2026-12-12) |
| | **[W-WINN]** Wikipedia, "Rodger Winn", `https://en.wikipedia.org/wiki/Rodger_Winn` (accessed 2026-12-12) |

Gaps: no page read gave typical position errors, nor the gyro compass or the mechanical log
(see the end). No page read described a daily situation report format.

## Grid squares (Marinequadratkarte)

- Positions were sent by radio as a short code of two letters plus four digits (six
  characters). The scheme came from the air force just before the war; the navy version was on
  a Mercator chart. [W-GRID]
- Large squares carry unique two-letter codes (the page names AE, BA, CA, AN, AJ). They are about
  486 nm on a side **[W-GRID]**. CA is said to cover the US east coast from near Portsmouth
  (New Hampshire) to Cape Fear. **[W-GRID]**
- The four digits name one small square of about 6 x 6 nm. Each digit picks one of nine
  (3 x 3) parts of the square above it, so the four levels divide the side by 3^4 = 81
  (486 / 81 = 6 nm; our arithmetic). Two digits give 81 squares of about 54 nm.
  **[W-GRID]**, **[UA-NAV]**
- Example: AN1879 lies east of northern Scotland, just south of Scapa Flow. **[W-GRID]**
- Two letters alone mean the whole large square; zeros replace digits when only a rough
  position is meant. **[UA-NAV]**
- Commanders in war diaries often added one to three letters (such as r., l., m., o., u., K.,
  E.) to place a point inside the small square, for example "l.o.E." for the upper left corner.
  **[UA-NAV]**
- Each boat held an address book (Adressbuch) to decode the squares; later, squares were sent
  with a secret offset that changed at random times, as the Germans suspected the Allies read
  the reports. **[W-GRID]**, **[UA-NAV]** (the offset detail rests on **[W-GRID]** alone).
- Another article says the grid replaced a meeting-point method in the short-signal book after a
  copy of that book was captured on 9 May 1941. **[W-KS]**
- Boats' own plots used degrees, minutes and tenths of a minute of latitude and longitude.
  **[UA-NAV]**

## Navigation aboard

- The sextant was the main method; sight reduction used the F-Tafel tables and a nautical
  almanac. Standard kit shown at the archive: a Cassens and Plath sextant, a Wempe chronometer
  and a celestial globe. **[UA-NAV]**, uboatarchive.net F-Tafel page
  (`https://www.uboatarchive.net/F-Tafel/Navigation.htm`, read 2026-12-12; index page only).
- Dead reckoning: late-war staff messages ask for very exact dead reckoning that allows for
  current (16 Nov 1944), and in enemy coastal water careful reckoning with a current atlas and
  no star fixes (24 Dec 1944). **[HW-7]**
- Late-war aids: radio beam stations (Elektra-Sonne) were observed from Biscay waters from
  April 1943, usable up to about 1,300 miles for the Sonne 6 station; a bearing was obtained by
  counting dots and dashes with an ordinary receiver and plotting on special charts. One boat
  crossed the mid-Atlantic for four weeks without star sights using them (31 Jan 1945).
  **[HW-7]**
- Depth contours: boats crossed known depth lines to fix position; U-480 reached its escort
  point this way after an 18-day cruise without a fix (2 Nov 1944). U-1004 measured depths over
  1,000 m by timing an echo (3 Nov 1944). **[HW-7]**
- The same source says faulty navigation caused costly coastal accidents, including collisions
  with other German vessels (24 Dec 1944), and that an uncertain position should be assumed
  at its least favourable. **[HW-7]**
- The boat's loop direction finder was for bearings on enemy transmitters, not for the boat's
  own fix; one loop reading is ambiguous by 180 degrees, resolved by known routes or by
  crossing bearings from other boats or from headquarters. **[UB-DF]**

## Time keeping

- War diary times are German legal time (DGZ), usually Central European Time, UTC+1; in summer
  periods it was UTC+2. **[UA-WX]**
- Summer time in the war: 1 Apr 1940 to 2 Nov 1942; 29 Mar to 4 Oct 1943; 3 Apr to 2 Oct 1944;
  2 Apr to 16 Sep 1945 (changeovers at 02:00 or 03:00). **[UA-WX]**
- Ship's clocks and the diary stayed on German legal time, so sunrise and sunset drifted from
  the local day; the page's example is the US east coast in winter, with sunrise at about 14:00
  and sunset about 24:00 ship's time. **[UA-WX]**
- The weather column was filled every 4 hours while surfaced (Beaufort wind, Douglas sea scale,
  cloud in tenths, visibility in nm). **[UA-WX]**

## BdU command practice

- BdU was the U-boat command, run from Kerneval in occupied France in the page's account;
  boats patrolled in lines across likely convoy routes; the boat that found a convoy reported
  to BdU, which ordered others to gather. **[W-WOLF]**
- BdU tracked each boat's daily position. The first boat on a convoy became the shadower,
  reporting course and speed; the attack was meant to fall together, ideally in one night.
  **[UB-WP]**
- From June 1940 the senior officer of a group held tactical control; the first pack operations
  were Prien (7 boats, 12-17 Jun 1940) and Rösing (5 boats, 12-15 Jun 1940). **[UB-WP]**
  An earlier pack try in Oct 1939 failed. **[W-WOLF]**
- Groups were first named for areas (West, Centre, South, Greenland) in 1941, with code names
  from August 1941. **[W-WOLF]**
- Named groups with dates and sizes, **[UB-WP]**: West (23 boats, 8 May-20 Jun 1941); Grönland
  (21, 10-27 Aug 1941); Markgraf (15, 27 Aug-16 Sep 1941); Störtebecker (19, 5 Nov-2 Dec 1941);
  Vorwärts (18, 25 Aug-26 Sep 1942); Panther (34, 6-20 Oct 1942); Haudegen (26, 19 Jan-15 Feb
  1943); Meise (34, 11-27 Apr 1943); Fink (28, 4-6 May 1943); Rügen (31, 7-26 Jan 1944);
  Preussen (31, 22 Feb-22 Mar 1944); Hagen (13, 13-21 Mar 1945); Faust (9, 16 Apr-1 May 1945).
- About 250 groups in all, typically 3 to 4 boats. **[UB-WP]** Convoy operations were halted in
  May 1943 after heavy losses and resumed about three months later. **[UB-WP]**
- Reports: a convoy contact, boat positions and weather were sent as Kurzsignale, about 25
  characters, enciphered, in about 20 seconds, to finish before a bearing could be taken.
  **[W-KS]** Weather went in a separate short weather code. **[W-KS]**
- Transmission slots: boats could send in fixed silent periods, in a five-second pause after
  every fortieth group, or when control signalled a clear circuit; control acknowledged by
  repeating the message with a serial number; no call signs were used. **[HW-8]**
- Almost all traffic was repeated on very low frequency so submerged boats could read it.
  **[HW-8]**
- Radio discipline: standing order of 4 Jan 1943 limited traffic to necessary reports in the
  shortest form; orders in spring 1943 forbade tuning transmitters while radiating (5 May 1943
  for Arctic boats). **[HW-8]**
- BdU Current Order No. 84 (August, year not stated): transmit only after definite enemy
  contact; tune without radiating; aircraft radar corrects bearing errors of 50 to 60 nm;
  alternate frequencies reduce risk. **[UA-84]** Similar order of 10 Aug 1943. **[HW-8]**
- By May 1944 weather reports mattered enough to accept the bearing risk: boats stayed
  submerged for hours and moved after sending. **[HW-8]**
- Radio silence made lost boats invisible, and BdU sometimes sent orders to boats already
  sunk. **[UB-WP]**
- Counter-direction-finding: off-frequency system from Oct 1943; the KURIER burst system tested
  4-28 Aug 1944 (600 words per minute) and used operationally only on 27 Jan 1945. **[HW-8]**

## Allied side

- HF/DF of U-boat signals began in January 1941 with seven stations; by the end more than forty
  US, British and Canadian stations gave bearings. **[HW-8]**
- Shore stations took bearings from two or more sites and passed them to escort commanders.
  **[NH-HFDF]**
- Ship sets: first Royal Navy set fitted to HMS Hesperus in March 1941; improved FH3 in July
  1941, on 25 escorts and rescue ships by January 1942; FH4 with a screen display, trialled
  Oct 1941, first of 30 production sets March 1942. **[NH-HFDF]**
- Ground-wave signals were usable to about 12 miles; operators told ground wave from sky wave to
  judge if a boat was close. **[NH-HFDF]**
- HF/DF is credited with about 24% of U-boat sinkings. **[W-HFDF]**
- The Admiralty's Submarine Tracking Room, within the Operational Intelligence Centre, existed
  at the 1939 outbreak; Rodger Winn took command on 1 Feb 1941 and it served as a model for a US
  counterpart. **[W-WINN]**
- Context only: Allied reading of German naval ciphers, helped by captures (U-110, 9 May 1941),
  fed the room. **[W-KS]**

## Conflicts and notes

- Pack size: **[UB-WP]** overview says the largest groups were about 20, while its list
  gives groups of 34. The list figures are used above.
- Short-signal duration: about 20 s **[W-KS]**; KURIER 454 ms **[W-HFDF]** vs about 460 ms
  **[W-KS]**.
