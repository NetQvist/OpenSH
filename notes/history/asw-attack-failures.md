# Why escort attacks failed: dead time, depth, patterns, conditions (history)

| | |
|-|-|
| **Status** | Historical reference |
| **Provenance** | All accessed 2026-12-19; text in our own words. **[K]** Kirkby, "Some mechanical features in anti-submarine weapons", Proc. IMechE 1948 (with the printed discussion), `https://engineersatwar.ww2.imeche.org/wp-content/uploads/2019/08/imeche_proceedings_kirkby_anti_submarine_weapons.pdf`. **[RP]** Tunnicliffe, "How to Sink a Submarine", Friends of the Canadian War Museum research paper 23, `https://friends-amis.org/wp-content/uploads/2020/10/RP-23-How-to-Sink-a-Submarine.pdf`. **[O11]** OEG Report 51 ch. 11, `https://ibiblio.org/hyperwar/USN/rep/ASW-51/ASW-11.html`. **[O3]**, **[O5]**, **[O6]**, **[O7]**: same report, chapters 3, 5, 6, 7 (`.../ASW-3.html` etc.). **[WH]** Wikipedia "Hedgehog (weapon)", `https://en.wikipedia.org/wiki/Hedgehog_(weapon)`. **[WC]** Wikipedia "Creeping attack", `https://en.wikipedia.org/wiki/Creeping_attack`. **[UD]** uboat.net "Depth charges", `https://uboat.net/allies/technical/depth_charges.htm`. **[UH]** uboat.net "Hedgehog", `https://uboat.net/allies/technical/hedgehogs.htm`. **[U427]** uboat.net U-427 page, `https://www.uboat.net/boats/u427.htm`, read through a search summary. **[U515]** U-boat Archive, U-515 interrogation report, `https://www.uboatarchive.net/U-515A/U-515INT.htm` (first 100,000 characters). **[CAN]** Canadian Navy history, "Fighting the U-Boats (1939-1945)", `https://www.canada.ca/en/navy/services/history/naval-service-1910-2010/fighting-u-boats.html`. **[NH]** naval-history.net, "Anti-submarine weapons", `https://naval-history.net/xGM-Tech-Anti-submarine%20Weapons.htm`. **[WD]** Wikipedia "Depth charge", `https://en.wikipedia.org/wiki/Depth_charge`. **[NU]** navweaps.com US ASW weapons, `https://navweaps.com/Weapons/WAMUS_ASW.php`. |

For the success rates see `asw-attack-statistics.md`; for the weapons `asw-attack-weapons.md`.
Damage a surviving boat suffered (lights, gauges, leaks, batteries) is in
`uboat-damage-and-losses.md` and is not repeated here.

## How an attack went and where time was lost

**Typical stern-drop attack (Mk VII era)**

1. Asdic holds the boat and the captain conns the ship so that the stern passes over the spot where
   the boat will be when the charges arrive **[K]**.
2. The beam depression is fixed, so contact is lost at a range of about three times the depth of
   the boat; for a boat at 200 ft that is about 600 ft (about 200 yd). "Even under favourable
   conditions" at least 30 s pass from loss of contact to dropping the first charge **[K]**, to which
   the sink time is added: 15-20 s for a boat at 200 ft **[K]**.
3. Total "blind time" of a stern attack: about a minute or more **[O11][RP]**; 45-90 s before Hedgehog
   **[O3]**. In a boat doing 6 kt that is some 300 yd of travel **[RP]**; the interwar assumption of
   6 kt and no deeper than 200 ft made blind time tolerable, deeper and faster boats did not
   **[K]**. OEG's worked example: 50 s from lost contact to explosion **[O11]**.
4. Charges thrown ahead cut blind time to as little as 15 s (Hedgehog 12 s sink including flight in
   OEG's table; 15-20 s in the 1941 estimate) **[O11][O3]**.

**OEG error budget** **[O11]**: aggregate plan (horizontal) error of the stern drop at 200 yd lost-contact
range and 25 s sink: 55 yd against a stationary boat, 91 yd at 3 kt, 99 yd at 5 kt, 124 yd at 7 kt,
117 yd for a highly evasive boat at 5 kt, 152 yd evasive at 7 kt. At sea: 55 yd for an experienced
test team (evasive about 3 kt, contact lost <100 yd) and 170 yd for a green team against a highly
evasive boat (about 5 kt, >100 yd, 20 s sink). Hedgehog at sea: 41 yd (contact never lost). Approach
error grows roughly as the square of blind time, evasion error as about the cube; depth error was
"large" for US gear but not measured, because few US ships had depth-finding sonar and the range at
which contact was lost was the only (rough) depth guide **[O11]**.

Sonar facts feeding that budget **[O11]**: bearing error about 2 degrees with the bearing deviation
indicator, 4-5 degrees without; probable range error about 11 yd; average range at which contact
was lost 176 yd (Jul-Dec 1942), 192 yd (Jan-Jul 1943), 223 yd (Aug 1943-Feb 1944), 279 yd (Mar 1944-May
1945) as boats dived deeper; sonar maximum ranges under about 1,000 yd made attacks difficult.

## Pattern layouts

- British standard pattern against a confirmed submarine: 10 charges (two traps, four throwers),
  against a "possible" submarine: 5 charges; creeping attack on a suspected stationary target: up to
  26 charges; an ex-Brazilian H-class destroyer with three traps and eight throwers made 17 **[NH]**.
- Kirkby's description of the ten-charge pattern: two layers of five, the plan made by rolling three
  charges off the stern at intervals and firing one from each side; the second, earlier, layer
  was of ballasted charges (17 ft/s) set 100-150 ft deeper, fired slightly earlier so that
  all burst nearly together; the spacing is purely a function of time and so scales with ship speed
  (about 15 kt, 25 ft/s); after wartime trials the upper layer was displaced sideways so
  that a charge's shock could not disable the next **[K]**. Example drill from Canada against a boat at
  75 ft: heavy from a stern rail, 3 s later two heavies from forward throwers plus a light from the other
  rail and a heavy from the first rail, 8 s later two lights from the after throwers plus a heavy
  and a light from the rails, then a last light from the rails **[RP]**. The two "diamond" patterns
  burst almost together **[RP]**.
- The pattern plan is "as large as possible" to cover uncertainty in boat position; the aim of
  larger patterns and more charges was to compensate the dead time **[K][RP]**.
- US: nine-charge pattern for OEG's theoretical figure; racks plus K-guns gave six to ten **[O11][WD]**.
- Coastal Command in June 1941 set an aircraft stick at 50 ft depth, 60 ft spacing; depth later
  reduced to 25 ft because 50 ft was too deep for boats that were surfaced or just diving; in 35 %
  of attacks the boat was still visible at release **[O3]**.

## Depth and fuze faults

- Early Asdic gave no depth; the captain guessed. Attackers therefore spread depth settings over
  part of the pattern **[RP][NH]**. A charge had to burst within about 20 ft of the hull to disable
  it, which at settings 100-150 ft apart is the main reason one pattern seldom hurt a boat **[K]**.
- Type VIIC pressure hulls were thicker (lighter framing, improved welded steel), so a Mk VII
  could split one only within 20 ft **[RP]**.
- Q attachment and Type 147 improved depth (300-700 ft, to about 800 ft) **[O6]**; experience
  discouraged Hedgehog use against boats below about 400 ft **[WH]**.
- Fuze/pistol hazards **[K]**: the joint between pistol and charge was the weakest point and a nearby
  burst could eject the pistol (a failed charge); inward motion at up to about 60 ft, outward further
  away. Remedy: stronger washers and the staggered layers. The pistols had an "opposed motion" device
  against countermining (a charge exploded by a neighbour's shock), which was a danger to the laying
  ship if it happened within seconds of firing. A 300 lb TNT burst gives about 950 lb/in2 at 100 ft; the
  impulse gives a neighbouring charge a speed of about 10 ft/s, like a drop from about 18 inches **[K]**.
- The early Mk VII sank with a drifting path: rolling off the rail gives the charge a Magnus lift
  that reduces its apparent sink rate until the spin dies; a pattern's real sink time is
  longer than a still-water calculation **[K]**.
- Heavy-charge safety limit: a ship at 15 kt must not be nearer than a distance and depth of the
  explosion given by the shock criteria to the after engine room bulkhead; for explosions at 50
  ft a sinking speed of more than about 10 ft/s was not permitted, so a fast-sinking charge could
  not be used against shallow boats, and the designers kept the slow one **[K]**.
- US weapons: US ships had "large depth errors"; Mk 6/7 pistols stopped at 300 ft until 1942-43
  extended them to 600 ft; Mk 8 magnetic pistols were unreliable **[O11][NU]**.
- In the Pacific, Japanese pattern depths were chosen for 200 ft test-depth boats; US boats beneath
  that survived until the settings were changed in 1943 **[WD]**.

## Contact lost and explosion disturbance

- A depth-charge explosion fouls the water for a long time: charges "tend to prevent effective use
  of the asdic" until the disturbance fades; Hedgehog misses leave sonar intact **[K]**. Another
  account says a pattern could blind sonar for about 15 min **[WH]**.
- OEG: wakes, knuckles, bubbles and explosion remnants give false echoes; contact often lost
  "permanently" after a few attacks; chance to regain contact 0.50-0.90 depending on team **[O11]**.
- 24 % of ahead-thrown practice attacks were on non-submarines, 12 % to 31 % by site; 31 % for the
  worst (Key West Mousetrap, 575 on, 259 off) **[O11]**.
- Search after contact loss: a plan built round the most probable position regained contact in
  44 % of hunts, a wrong plan in 28 % **[O7]**; the 2nd Escort Group held U-202 for 14.5 h
  with a square search and 19 SBTs (bathythermograph readings) until its batteries ran down **[O5]**.

## Water, sea and weather conditions

- Sound conditions: poor-to-bad sound conditions gave 5-7 % damaging incidents against 22-27 % in
  good-to-fair (US attacks) **[O11]**.
- Sea state: calm to slight 17-20 %, moderate 10-20 %, rough or worse 1-8 % **[O11]**.
- Spray soaked the Hedgehog launcher in heavy North Atlantic seas; firing-circuit faults on the
  wet launcher left incomplete patterns **[WH]**. The Mousetrap's first 85 lb round was too heavy
  to handle in rough weather **[NU]**.
- Layers: in the Gulf of St Lawrence and off the Atlantic coast of Canada fresh surface water lies
  over salt water; in summer the beams are bent up into a thin surface layer, in winter sharply
  down into the bottom, and a boat below about 15 m was reported beyond Asdic's reach ("safe as in
  the bosom of Abraham"); U-1232 was rammed by HMCS Ettrick off Halifax in 1945 without the
  frigate gaining contact **[RP][CAN]**. Boulder-strewn bottoms off Halifax scattered the echoes
  and ships often tracked themselves **[CAN]**.
- Shallow inshore water in 1944-45: boats lay on the sea bed (bottomed) with near-immunity from
  Asdic; shallow-water reverberation, wrecks and anti-Gnat noisemakers hid them; once Asdic held and
  identified a boat the kill chance was about 50 % (invasion period) **[O7]**.
- Calm, foggy weather in May 1943 helped the escorts; bad weather reduced their efficiency **[O5]**.

## Crew drill, confidence and Hedgehog's "failure"

- In early 1943 the Royal Navy fired Hedgehog so seldom that captains were ordered to explain why
  they had not used it on an underwater contact; the official blame was inexperience and lack of
  confidence **[WH]**. A miss made no explosion, so crews felt the weapon had failed and it was
  unpopular because it gave no "deterrent" shock **[K][RP]**.
- A designer's 1948 remark: "the battle of the Atlantic was won in 1943 by the depth charge", and
  that under war conditions it took longer to train men to like and use a new weapon than to design
  and produce it **[K]**.
- Recovery: Hedgehog's rate rose from about 5 % to about 20 % with DMWD-led training at Londonderry
  and shared reports of successful attacks **[WH]**; 7.5 % in late 1943, 20+ % by 1945 **[O11]**.
- US team training: Bermuda/Key West practice showed 13-31 % of ahead-thrown attacks on false targets;
  operator inexperience was one cause **[O11]**.
- 1941 Canadian group training did not exist; Prentice's group trained over twenty corvettes in four
  months in 1942; "quick attacks" at a steady 12 kt kept contact to the final attack **[CAN]**.
- Squid results above theory: the sample is small; non-lethal hits still forced boats to surface
  **[O11]**.

## Attacks that failed or dragged on

- U-515, 9 April 1944: about 8 h from first contact, 3.5 h of sustained attack, two Hedgehog
  attacks, about 82 depth charges (71 and 11 by two ships), series of about 11-13 and then 7; the first
  8 well-placed charges briefly put out the lights, and the boat only surfaced after leaks and trim loss
  not from one decisive charge **[U515]**.
- Longest hunts named by OEG: 30 and 38 h; a Mediterranean hunt 76 h, eight ships and three aircraft;
  one boat rammed and pinned for 10 min **[O6]**. U-744: 32 h, three hours of depth-charge barrages
  caused leaks, then surfacing **[CAN]**.
- OEG: 70 % of U-boat attacks on convoys frustrated by escorts early in the period (Oct 1942+); the
  boats typically torpedoed two ships and escaped detection in about half the attacks **[O5]**.
- Most boats sunk by depth charges alone died from accumulated damage, not one lethal charge **[UD]**.
- U-427 (April 1945): the number of charges thrown in a single convoy attack was given by
  uboat.net as 260 from the boat's war diary, with a "678 total" figure it could not verify **[U427]**.

## Creeping attack (two ships)

One ship held Asdic contact from a distance, the other came in silently with its set off and
dropped when told; the director released the signal when her range exceeded the boat's Asdic
reach plus the distance the charges would sink **[WC]** (search summary). It needed practice, was
costly in time and ships, and remained in use after Hedgehog and Squid **[WC]**. The "3 ships abreast
directed by a fourth" variant is also reported. Walker's group used it. Per OEG, coordinated
incidents were two to three times as effective as independent ones (see statistics file).

## Gaps and conflicts

- I found no wartime figure for depth-setting error in metres or feet; OEG states it was large
  and unmeasured, and the only quantified depth result is Squid's 30-ft standard error assumption.
- The 15-minute sonar-blinding time after a depth-charge pattern is from one Wikipedia article only
  **[WH]**.
- U-427's "678" charges: uboat.net says it could not verify; its own diary count was 260 for one
  attack **[U427]**.
- Wikipedia's Creeping-attack page gives no numbers; no source here gives the distance between
  the two ships.
- Some "rules" (20 ft kill distance, 5 % success) are quoted by many pages from the same
  few sources and are not independent.
- Hedgehog bombs exploding in wet weather: I found no source for a fuze-sensitivity claim,
  only the firing-circuit problem.
