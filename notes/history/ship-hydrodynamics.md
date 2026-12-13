# How 1939–45 surface ships behave in the water (history and naval architecture)

| | |
|-|-|
| **Status** | Historical and physics reference; not knowledge about the original game |
| **Provenance** | Accessed 2026-12-12 (ADR 0012, and the "general physics literature" clause of `instructions/clean-room.md`). Read by fetch tools; text in our own words. Sources are listed per section with a short tag. Where a value is the standard textbook relation and no page was opened for it, the line says **[NA]** (naval-architecture common knowledge, confidence Likely at best). Model comparison: `documentation/simulation/physics-review-ships.md`. |
| **Related** | Ship dimensions and machinery: `merchant-ships.md`, `escort-ships.md`, `capital-ships.md`. Sinking statistics: `sinking.md`. Sea states: `weather-and-sea.md`. U-boat handling: `uboat-performance.md`. Escort attack practice: `asw.md`, `convoy-escort-practice.md`. This note does not repeat their tables. |

Confidence per line: **C** = stated plainly by the opened source, **L** = derived or secondary,
**U** = unverified. Tags:
**[LS]** "Liberty ship", `https://en.wikipedia.org/wiki/Liberty_ship`.
**[T2]** "T2 tanker", `https://en.wikipedia.org/wiki/T2_tanker`.
**[FC]** "Flower-class corvette", `https://en.wikipedia.org/wiki/Flower-class_corvette`.
**[FL]** "Fletcher-class destroyer", `https://en.wikipedia.org/wiki/Fletcher-class_destroyer`.
**[HS]** "Hull speed", `https://en.wikipedia.org/wiki/Hull_speed`.
**[KW]** "Kelvin wake", `https://en.wikipedia.org/wiki/Kelvin_wake`.
**[BW]** "Bow wave", `https://en.wikipedia.org/wiki/Bow_wave`.
**[MH]** "Metacentric height", `https://en.wikipedia.org/wiki/Metacentric_height`.
**[HO]** "HMS Hood", `https://en.wikipedia.org/wiki/HMS_Hood`.
**[TL]** "Torricelli's law", `https://en.wikipedia.org/wiki/Torricelli%27s_law`.
**[PM]** "Permeability (nautical)", `https://en.wikipedia.org/wiki/Permeability_(nautical)`.
**[AR]** "HMS Ark Royal (91)", `https://en.wikipedia.org/wiki/HMS_Ark_Royal_(91)`.
**[RO]** "HMS Royal Oak (08)", `https://en.wikipedia.org/wiki/HMS_Royal_Oak_(08)`.
**[BA]** uboat.net, HMS Barham, `https://uboat.net/allies/merchants/ship/1206.html`.
**[JU]** "USS Juneau (CL-52)", `https://en.wikipedia.org/wiki/USS_Juneau_(CL-52)`.
**[LB]** "USS Liscome Bay", `https://en.wikipedia.org/wiki/USS_Liscome_Bay`.
**[RJ]** "USS Reuben James (DD-245)", `https://en.wikipedia.org/wiki/USS_Reuben_James_(DD-245)`.
**[LA]** "RMS Laconia (1921)", `https://en.wikipedia.org/wiki/RMS_Laconia_(1921)`.
**[AT]** "SS Athenia (1922)", `https://en.wikipedia.org/wiki/SS_Athenia_(1922)`.
**[LN]** "Lancastria", `https://en.wikipedia.org/wiki/Lancastria`.
**[BO]** "USS Borie (DD-215)", `https://en.wikipedia.org/wiki/USS_Borie_(DD-215)`.
**[HE]** "HMS Hesperus (H57)", `https://en.wikipedia.org/wiki/HMS_Hesperus_(H57)`.
**[HA]** "HMS Harvester (H19)", `https://en.wikipedia.org/wiki/HMS_Harvester_(H19)`.
**[SO]** SOLAS chapter II-1 regulation 29 (steering gear), as quoted by national copies, e.g.
`https://laws-lois.justice.gc.ca/eng/regulations/sor-90-264/page-9.html` (search result
summaries; a post-war rule, used only as an order of magnitude).
**[WH]** Woods Hole, *Marine Fouling and Its Prevention* (1952), ch. 2,
`https://darchive.mblwhoilibrary.org/bitstream/1912/191/9/chapter%202.pdf` (HTTP 403; only
search-result excerpts were read, so **L** at best).
The section "Manoeuvring" has its own source list.

## Hydrostatics, loading and roll

- Displacement Δ = ρ·V with ρ ≈ 1.025 t/m³; block coefficient C_b = V/(L·B·T): about 0.70–0.80
  for slow full merchant ships and tankers, 0.45–0.55 for destroyers, corvettes and cruisers
  **[NA]**.
- Loaded vs ballast **[LS][T2][NA]**: a Liberty ship displaced about 14 245 long tons at 8.5 m
  (C); its light ship was a little over a quarter of that (**L**: deadweight 10 865 t of
  14 245 t). A T2 displaced about 21 100 t (C), full-load draught 9.4 m for the Navy version
  (C). In ballast a merchant typically floated at 40–60 % of its laden draught with a large
  trim by the stern **[NA]**. Westbound convoys carried mostly ships in ballast (history
  context: `merchant-ships.md`, convoys).
- Metacentric height GM = KB + BM − KG; free surface of a slack tank reduces it by
  ρ_l·i/(ρ·V), i = l·b³/12 of the tank, so it grows with the cube of the tank width and two
  longitudinal divisions cut it by a factor of nine **[MH]** (C).
- GM values: HMS Hood about 1.3 m at deep load, chosen low for a steady gun platform **[HO]**
  (C). Design guidance puts GM at a few per cent of the beam **[MH]** (search excerpt of an
  MIT handout, **L**). Typical figures **[NA]**: loaded cargo ships 0.3–1.5 m, ships in ballast
  2–4 m (stiff, jerky roll), destroyers 0.6–1.2 m, cruisers and battleships 1.5–3 m.
- Roll period T_φ = 2π·k_xx/√(g·GM) with the roll radius of gyration k_xx (plus added inertia)
  about 0.35–0.45 B, i.e. T_φ ≈ 0.8·B/√GM in s with B and GM in m **[MH][NA]** (form C, the
  constant L). [MH] quotes about 12 s for passenger ships and 6–8 s for tankers and
  freighters (C, weak source; 6–8 s fits stiff ships in ballast, laden full ships roll at
  about 10–14 s **[NA]**).
- Flower corvettes rolled notoriously: total rolls of about 80° (40° each way) were common in
  heavy weather, yet the class counted as very seaworthy **[FC]** (C). The short, beamy hull
  (62.5 × 10.1 m, 925–1015 t) with a quick roll explains it.
- Fletcher class: 2050 t standard / 2500 t full load, 112.5 m waterline, 12.0 m beam, 5.3 m
  draught; the preceding Sims class was top-heavy and needed ballast **[FL]** (C).
- Reserve buoyancy = the watertight volume above the waterline; a laden merchant at its
  load line keeps roughly 25–40 % of its displacement as reserve, a ship in ballast far more,
  warships 50–100 % (high freeboard) **[NA]**.

## Flooding and sinking

### Physics

- Inflow through an opening at depth h below the outside water (minus the inside level):
  Q = C_d·A·√(2·g·h), C_d about 0.6–0.65 for sharp-edged holes **[TL]** (C). A torpedo hole of
  about 30 m² centred 4 m deep therefore admits around 160 m³/s at first; the rate falls as
  the compartment fills and the head difference drops, so a hold or engine room fills to the
  outside level within a minute or two **[NA]**.
- Permeability (share of a space water can fill), the regulation values: accommodation and
  voids 0.95, machinery 0.85, cargo and stores 0.60 **[PM]** (C); an empty hold 0.95 (L).
- Tankers: a cargo tank of oil (ρ about 0.85–0.9) breached below the waterline exchanges oil
  for sea water, so the added weight is only the density difference, about 15 % of the tank
  volume; with many small tanks and no large holds a tanker has a great deal of buoyancy left
  after a hit **[NA]**. Fire is the larger danger.
- Progressive flooding through open hatches, vent trunks and doors decides many losses: Ark
  Royal lost her restarted boiler when water spread through a full-width fan flat **[AR]**
  (C); Royal Oak's open side scuttles went under at about 15° of list and sped the heel
  **[RO]** (C).
- Loss modes **[NA]**: *foundering* (flooding exceeds the reserve buoyancy, the ship sinks
  more or less level or by the flooded end), *capsize* (off-centre flooding plus free surface
  remove the righting moment: list grows, often after tens of minutes, then a fast roll-over),
  *plunge by bow or stern* (trim lifts the other end until the deck edge goes under and the
  rest follows quickly), *breaking in two* (hull girder overloaded by a hit amidships, by
  the uneven loading of flooded holds or by a magazine/boiler explosion), and *explosion*
  (magazine, ammunition cargo, boilers).

### Examples (time from first hit to sinking, mode)

| Ship (type) | Hits | Time | Mode | Source |
|---|---|---|---|---|
| Barham (battleship, 1941) | 3 torpedoes | about 4 min | rolled over, after magazines exploded | [BA] (explosion C, time L) |
| Royal Oak (battleship, 1939) | 4 (two salvoes) | 13 min after the second salvo | list 15°, hung at about 45°, capsized | [RO] C |
| Ark Royal (carrier, 1941) | 1 | about 14.7 h | slow list (18° after 20 min, 27° after 12 h), then capsized and broke | [AR] C; hole about 40 × 9 m |
| Juneau (light cruiser, 1942) | 2nd hit on a damaged ship | about 20 s | magazine, broke in two | [JU] C |
| Liscome Bay (escort carrier, 1943) | 1 | 23 min | bomb magazine exploded, stern blown off | [LB] C |
| Reuben James (old destroyer, 1941) | 1 | bow at once, stern about 5 min | forward magazine, broke in two | [RJ] C |
| Laconia (liner 19 695 GRT, 1942) | 2 | 61 min | by the bow | [LA] C |
| Athenia (liner, 1939) | 1 (engine room) | about 15 h | by the stern | [AT] C |
| Lancastria (liner, 1940; bombs) | bombs | about 20 min | capsized after a counter-list | [LN] C |

- Flower corvettes lost to torpedoes (e.g. Alysse, Mimosa, Levis, Spikenard, Regina,
  Alberni, Shawinigan) mostly went down within minutes, several with almost all hands
  **[FC]** (dates C, times not given). Small escorts hit amidships typically broke in two.
- Freighters with ore or other dense cargo sank in one to three minutes; ships with grain,
  timber or empty holds floated for hours (search excerpts only, **U**; aggregate statistics
  in `sinking.md`: about 70 % of the merchant ships sunk went down within 15 minutes).
- Brittle fracture: nearly 1500 serious fractures in wartime welded ships; twelve broke in
  half without warning, three of them Liberty ships **[LS]** (C). The T2 Schenectady broke in
  two alongside the fitting-out quay in calm cold water in January 1943 **[T2]** (C).
- Damage control: Ark Royal's organised damage control began 49 min after the hit; pumps from
  a destroyer alongside helped for a time **[AR]** (C). No pump capacities were found.

## Resistance and propulsion

- Froude number Fn = V/√(g·L). The "hull speed" V ≈ √(g·L/2π) (Fn ≈ 0.40, about
  2.43·√L(m) kn) is where the transverse wave equals the hull length; wave-making resistance
  rises steeply from Fn ≈ 0.35 and peaks near Fn ≈ 0.5, with no wall at hull speed **[HS]** (C).
- Power needed: about ∝ V³ for slow ships (Fn < 0.25, mostly friction), rising to ∝ V⁴–V⁵
  through Fn 0.3–0.5, flattening again beyond the hump (destroyers at full power) **[NA]**.
  Slow merchants run at Fn 0.14–0.20 (Liberty about 0.16 **[LS]**: 2500 hp, 76 rpm, 11–11.5 kn,
  C), corvettes and frigates near 0.33 (Flower 2750 ihp, 16 kn **[FC]**, C), destroyers
  0.5–0.6 (Fletcher 60 000 shp, 36.5–38 kn, 2 shafts **[FL]**, C).
- Machinery **[NA]**: the triple-expansion steam engine (Liberty, Flower, trawlers, tramps)
  reverses by shifting its valve gear in seconds and develops nearly full power astern;
  geared turbines (destroyers, cruisers, fast cargo liners, T2 types) reverse through a
  smaller astern turbine of about 40–60 % of ahead power and take tens of seconds to a few
  minutes to change direction safely; turbo-electric drive (T2-SE-A1) reverses quickly with
  the motors; direct-drive diesels must stop and restart in reverse on compressed air (a
  limited number of starts), about 10–30 s. Raising steam from cold took hours (**U**).
- Propulsive efficiency (thrust power / shaft power) 0.55–0.70 for single-screw merchants,
  about 0.6 for fast twin-screw warships **[NA]**.
- Fouling **[WH]** (L, excerpts): pre-war US Navy rules allowed fuel consumption to rise 3 %
  a month out of dock; a Japanese destroyer's resistance at 16 kn doubled after 375 days out
  of dock, and at a fixed tow force its speed fell from 20 to 15.4 kn.

## Manoeuvring

Sources: **[OU]** Admiralty, *Remarks on Handling Ships* (O.U. 5274, 1934; Canadian reprint
1941), OCR copy at `https://globalmaritimehistory.com/wp-content/uploads/2023/06/OU5274_Handling_Ships_1934_1941_OCRd.pdf`
(read; the OCR lost the numbers of its Tables 1–5, which give turning, gaining and losing
way for Nelson, Queen Elizabeth, Hood, destroyers and sloops: reading the page images would
fill several gaps below). **[EB]** *Encyclopaedia Britannica* 1911, "Ship", warship trials,
`https://en.wikisource.org/wiki/Page:EB1911_-_Volume_24.djvu/1025` (pre-1914 ships).
**[IO]** "Iowa-class battleship", `https://en.wikipedia.org/wiki/Iowa-class_battleship`.
**[DH]** destroyerhistory.org Fletcher page, `https://destroyerhistory.org/fletcherclass/index.asp?pid=200`
(the page did not load; search summary only, L). **[BI]** navweaps.com, Bismarck article,
`https://navweaps.com/index_inro/INRO_Bismarck.php`. **[ASW]** US Navy ASW / escort of
convoy instructions, `https://www.ibiblio.org/hyperwar/USN/ref/ASW-Convoy/ASW-Convoy-4.html`.
**[KS]** Wärtsilä encyclopedia, manoeuvring criteria and tests,
`https://www.wartsila.com/encyclopedia/term/manoeuvring-criteria` (search summary, L).
**[SM]** sea-man.org "Ship maneuvering", `https://sea-man.org/ship-maneuvering.html`
(a modern ferry). **[KD]** knowledgeofsea.com, stopping of a modern diesel ship,
`https://knowledgeofsea.com/?p=940`. **[TD]** ship-turning tool citing Yasukawa and Kim
(2021), `https://tom-dickson.com/tools/ship-turning/`. **[IT]** ITTC recommended procedure
7.5-02-07-02.1, `https://www.ittc.info/media/11888/75-02-07-021.pdf` (search summary, L).

### Turning

- Terms **[OU]** (C): advance (distance gained along the original course until the heading
  has changed 90°), transfer (sideways distance at 90°), tactical diameter (transfer at 180°).
  Most warships had about 35° of full rudder; the rudder's turning effect peaks near 40°.
  The pivot point lies 1/6 to 1/3 of the length abaft the stem when going ahead.
- Speed in the turn falls fastest between 20° and 90° of turn and goes on falling to about
  180° **[OU]** (C; table numbers lost). A modern 90 m twin-screw ferry at 35° lost 57–63 %
  of its speed in the turn and turned in 2.6–2.8 L **[SM]** (C; an upper bound for speed
  loss). Ordinary single-screw merchant ships lose roughly a third to a half **[NA]**.
- Heavy ships' turning circles change little with speed; destroyers' circles grow
  considerably with speed **[OU]** (C). Long, fine, fast ships (battlecruisers, cruisers,
  destroyers) turn wide; battleships turn tighter but are less steady on a course. Less
  draught or trim by the stern widens the circle, trim by the bow and bilge keels tighten it
  **[OU]** (C).
- Figures:

| Ship | Tactical diameter | Speed, rudder | Source |
|---|---|---|---|
| Iowa class (270 m) | 744 m (814 yd), 2.8 L | 30 kn | [IO] C |
| Iowa class | 695 m (760 yd), 2.6 L | 20 kn | [IO] C |
| Fletcher class (115 m) | about 870 m (950 yd), 7.6 L | 30 kn | [DH] L |
| Sumner / Gearing (115–119 m) | about 640–660 m (700–725 yd), 5.5 L | 30 kn | [DH] L |
| Destroyer of about 900 t, 82 m (pre-1914) | 503 m (550 yd), 6.1 L / 274 m (300 yd), 3.3 L | 30 kn / 15 kn | [EB] C |
| Battleship / cruiser / destroyer (pre-1914) | 410 m / 690 m / 275 m | about 12 kn, 35° | [EB] C |
| Battleships and cruisers (pre-1914) | 2.7–6.7 L, fast cruisers widest | | [EB] C |
| Fleet manoeuvring standard | 800 yd (730 m); destroyer and cruiser plans 1000 yd (915 m) | | [OU] C |
| Escort patrol plans | computed for a 1000 yd (915 m) tactical diameter, 12 kn escorts | | [ASW] C |
| Modern merchant criteria | advance < 4.5 L, tactical diameter < 5 L; typical 3–4 L at 35° | | [KS] L |

- No turning figures were found for the Flower, River, destroyer escorts, Liberty, Victory,
  T2 or C2/C3 (gap). The claim that a Flower could turn inside a U-boat appears only in
  popular articles (U). By the 32°-rudder trials in `uboat-performance.md` a Type VIIC turned
  in 270 m (4.0 L) at full speed, so an escort needed a tactical diameter under about 4 L
  (240 m for a Flower) to out-turn it.
- Bismarck's three screws gave about a third less turning moment from the screws than a
  four-screw ship, and she proved hard to steer by screws alone in trials **[BI]** (C).
- Heel **[OU]** (C): first briefly inward (rudder force), then outward as the swing builds;
  noticeable in fast modern ships. Steady outward heel, standard estimate **[NA]**:
  tan φ = V²·(KG − T/2)/(g·R·GM), giving 10–15° for a destroyer at speed with a GM near 1 m.
- Rudder put-over: steam steering gear put the helm hard over in 10–20 s on pre-1914
  warships **[EB]** (C); the post-war merchant rule asks for 35° on one side to 30° on the
  other in at most 28 s at full speed **[SO]** (about 2.3°/s). Merchant rudders were much
  smaller than warship rudders **[EB]** (C).
- Nomoto first-order constants (K′ = K·L/U, T′ = T·U/L): a container-ship model fitted to a
  35° test gave the "effective" K′ = 1.21, T′ = 1.46, with a steady turning radius
  R = L/(K′·δ) **[TD]** (C). Linear K′, T′ identified from small-rudder zig-zags are much
  larger (Mariner class: K = 0.185 /s, T = 107 s at 161 m and 7.7 m/s **[IT]**, i.e. K′ ≈ 3.9,
  T′ ≈ 5.1, our conversion) and valid only for small rudder angles and one speed **[IT]** (L).
  Full-form tankers have T′ of 3–6 and can be directionally unstable **[NA]**.

### Twin screws, engines and stopping

- Out-turning screws were standard; in a turn the inner screw slows and the outer speeds up
  unless steam is adjusted. With one screw ahead and the other astern, battleships and
  cruisers can turn on the spot; reversing the inner screw mainly shortens the advance at low
  speed. With one engine stopped a heavy ship needs about 10° and a destroyer about 7° of
  opposite rudder to hold a course **[OU]** (C). Single-screw ships' sterns walk sideways
  going astern **[OU]** (C).
- Astern power was "a weak point" in many warships; in the cruiser Leander the inner engines
  needed 90 s to reach half speed astern from 14 kn ahead. Destroyers had enough astern
  power to start a turn from rest; cruisers and battlecruisers lost their way after about
  135° of a turn with the inner engines reversed **[OU]** (C).
- A modern diesel merchant ship stops in about 5–12 L over 4–10 min: the engine can be
  reversed after about 3 min and reaches about 60 % power astern after about 5 min;
  immediate full astern cavitates and lengthens the stop **[KD]** (C, modern). Diesel ships
  stop in about 70 % of a turbine ship's distance (search summary, L). No 1940s merchant
  crash-stop figure was found.

### Escorts and convoys

- Escort speeds: at least convoy speed + 2 kn and if possible at least 12 kn; counter-attacks
  at the highest speed that still allows a good sonar search **[ASW]** (C); about 15 kn was
  the usual upper limit for sonar (search summary, L; `asw.md` has the attack procedure).
- Escort patrol (zig-zag) plans for convoys of 8, 9 and 10 kn: 15–17 course changes per
  cycle of about 56–58 time units (minutes, Likely), largest single change 100–140°,
  station check at unit 30 **[ASW]** (C). Zig-zagging was judged useless for slow convoys
  under about 12 kn on a broad front; a 15 kn convoy's escorts zig-zagged at 17 kn **[ASW]**
  (C). Convoy geometry: 1000 yd between columns, 500 yd between ships, 400 ft ships; station
  errors of about ±10° in course and ±1 kn in speed at close range **[ASW]** (C).
- Station keeping **[OU]** (C): never drop astern of station (ground lost takes longer to
  regain than to lose); ships lose way under rudder, so a column bunches in a turn.
- A zig-zag of ±θ costs a share 1 − cos θ of the speed of advance plus the time lost in the
  turns (±20°: 6 %; ±30°: 13 %; our arithmetic). Convoys made good 0.5–1 kn less than their
  nominal speed (search summary, L).

## Seakeeping and speed in waves

- Natural periods **[NA]**: heave and pitch of a conventional hull both about
  2.4·√T s (T draught in m), i.e. 6–8 s for merchant ships, 4–5 s for escorts; roll as above.
  Pitch amplitude depends mostly on the ratio of wave length to ship length: ships much
  longer than the waves barely pitch, short escorts ride every Atlantic sea.
- Involuntary speed loss (same power) grows roughly with the wave height squared over the
  length and is largest head to sea; the empirical Townsin–Kwon formulae express it in
  per cent of the calm-water speed from the Beaufort number, a heading factor (1 head on,
  less with the sea on the bow, beam or quarter), a speed/form factor and a displacement
  term (formula seen in search excerpts only, coefficients not verified, **U**; the Kwon
  thesis page was unreachable). Voluntary slowing to avoid slamming, green water and racing
  propellers usually comes first for small fast ships **[NA]**.
- Slamming and green water **[NA]**: slamming when the forefoot leaves the water (relative bow
  motion beyond the forward draught), most likely in ballast and head seas; destroyers in an
  Atlantic gale typically had to come down to 10–15 kn. A gale slowed convoy ONS 5 to about
  20 nautical miles a day (`merchant-ships.md`).

## Visual cues of speed

- Kelvin wake: the wave pattern lies within ±19.47° of the track in deep water, its cusp
  wavelets at about 53° to the track **[KW]** (C). Transverse wave length λ = 2π·V²/g (from
  the deep-water dispersion relation; 10 kn → 16 m, 20 kn → 66 m, 30 kn → 148 m).
- Bow-wave height depends on speed, draught, bow shape and depth of water; no simple rule
  in [BW] (C). A working estimate is a bow wave of order V²/2g scaled by the bow's fullness
  (about 0.3–0.6 of V²/2g) **[NA]**: about 0.5–0.7 m at 10 kn, 3–4 m for a destroyer at 35 kn.
- Smoke **[NA]**: coal-fired ships (many tramps and old freighters) smoked heavily, worst
  when stoking or changing speed; oil-fired ships smoked mainly when boilers were lit or
  forced; convoy orders tried to limit funnel smoke (no source opened, **U**).

## Collision and ramming

- Kinetic energy E = ½·m·v² (plus about 5–10 % added mass in surge): a 2500 t destroyer at
  15 kn carries about 74 MJ, at 25 kn about 200 MJ. Minorsky's correlation (energy absorbed
  is roughly linear in the volume of steel destroyed in both ships) is the standard collision
  estimate; its coefficients were not verified (**U**).
- USS Borie rammed U-405 (1 Nov 1943) in 15–20 ft seas: a wave put her bow on the boat's
  foredeck and the two hulls were locked together; her forward hull seams opened, the
  forward engine room flooded, power failed, and she was down to about 10 kn; she was lost
  next day **[BO]** (C).
- HMS Hesperus rammed U-93 (Jan 1942; glancing blow: forward flooding, buckled starboard
  plating and bent propeller tips, two to three months' repair) and U-357 (Dec 1942; bottom
  opened for nearly a quarter of her length, about three months' repair) **[HE]** (C).
- HMS Harvester rammed U-444 (March 1943) and was badly damaged, including her propellers;
  stopped, she was torpedoed and lost **[HA]** (C).
- So ramming a surfaced U-boat usually sank it but put the escort in dock for months or
  crippled it at once: the U-boat's pressure hull was stronger than an escort's thin bow and
  bottom plating.
