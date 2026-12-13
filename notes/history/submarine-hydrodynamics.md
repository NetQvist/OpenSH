# Submarine hydrodynamics and handling: physics and WWII figures (history)

| | |
|-|-|
| **Status** | Historical and physics reference; not knowledge about the original |
| **Provenance** | Accessed 2026-12-12 (ADR 0012), text in our own words, figures as the sources give them. **[P]** "Preliminary U-boat Information for U-boat Type VIIC" (German navy, 1940; English translation), U-boat Archive, `https://uboatarchive.net/Manual/Manual.htm` (sections/pages below). **[R]** Admiralty "Report on U-570 (H.M.S. Graph)", C.B. 4318, 1943, `https://uboatarchive.net/U-570/U-570BritishReport.htm`. **[I]** "Interrogation of U-Boat Survivors, Cumulative Edition", diving chapter, `https://uboatarchive.net/KTB/KTBNotesDivingCumulativeEdition.htm`. **[BE]** V. Bertram, "Submarine Hull Design" (lecture notes, NTNU, 2012), `https://ntnu.edu/documents/20587845/1266707380/2012Chennai_SubmarineDesign.pdf` (it reproduces a resistance breakdown from Burcher and Rydill). **[PY]** H. E. Payne III, "Submarine Maneuvering Instability", The Submarine Review, Naval Submarine League, January 1988, `https://archive.navalsubleague.org/?p=2573`. **[S]** Web-search summaries only (pages not read in full; confidence at most Likely): DTIC report ADA288546 on wave forces on submerged bodies; Conway et al. 2018 (University of Melbourne, near-surface heave force). **[T]** Standard naval-architecture and physics results recalled from textbooks, not re-read this session (Likely): Renilson, *Submarine Hydrodynamics* (Springer, 2nd ed. 2018); Burcher and Rydill, *Concepts in Submarine Design* (CUP 1994); Lewis (ed.), *Principles of Naval Architecture* (SNAME 1988-89); Faltinsen, *Sea Loads on Ships and Offshore Structures* (CUP 1990); Fossen, *Handbook of Marine Craft Hydrodynamics and Motion Control* (Wiley 2011); Nomoto et al., "On the steering qualities of ships" (1957); Ross, *Mechanics of Underwater Noise* (1976); linear (Airy) wave theory; the UNESCO 1980 equation of state of sea water. **[D]** Our own arithmetic on the figures above (shown, so it can be checked). Earlier history notes are linked, not repeated. |

What a real WWII boat does in the water, for the OpenSH physics. The model comparison and
the proposal are in `documentation/simulation/physics-review-submarine.md`. Type VIIC handling trials
(turning circles, rudder times, dive angles, depths) are in `uboat-performance.md`; other
types in `uboat-handling-other-types.md`; dimensions and powers in `uboat-types.md`; engines,
batteries and snorkel in `uboat-equipment.md`; tanks and compartments in
`uboat-interiors.md`; damage and flooding in `uboat-damage-and-losses.md`; sea scales in
`weather-and-sea.md`.

Confidence per item: **C** confirmed by a historical document read, **L** likely (textbook
physics, or several consistent sources), **U** unknown/guess.

## 1. Hydrostatics

### Displacement, reserve buoyancy, tanks

- A surfaced boat floats on its **reserve buoyancy**: the volume of watertight hull and
  empty tanks above the waterline. Diving floods the **main ballast tanks** (MBT) to
  remove it; their volume is roughly the reserve buoyancy, so with them full the boat is
  close to neutral **[T]** (L).
- VIIC: surfaced 784 t with MBT/fuel tanks 2 and 4 full of fuel (739 t empty), submerged
  883 t; reserve buoyancy only 99 t with the fuel in tanks 2 and 4, judged small by British
  standards **[R]** ch. VII (C). Main ballast volumes **[P]** pp. 4-6: tank 1 30.7 m³,
  tank 3 (inside the pressure hull) 47.75 m³, tank 5 25.15 m³, total ballast 103.6 m³,
  152.8 m³ counting the saddle tanks 2 and 4 used for fuel or ballast (C). Reserve
  buoyancy is therefore about 13 % of the surfaced displacement (99/784, **[D]**); US fleet
  boats carried about 30 % (Naval Submarine League summary, **[S]**, L).
- **Variable tanks** (inside the pressure hull) do the fine trim **[P]** pp. 4-6 (C):
  regulating tanks 2 × 7.6 m³ plus regulating/reserve-fuel tanks 2 × 4.7 m³; trim tanks
  fore and aft 3.6 / 3.55 m³ (moving water between them changes pitch trim); torpedo
  compensating tanks 2.35 + 2 × 5.75 m³ (take on water as torpedoes leave); negative
  buoyancy tanks 2 × about 1-2 m³ (the source gives 2.07 m³ each in one table and 1 m³
  in another); bow and stern buoyancy tanks 8.0 / 4.28 m³.
- **Negative tank**: flooded on a quick dive to make the boat a few tonnes heavy and bow
  heavy, blown once below periscope depth so the boat does not overshoot **[T]** (L; the
  VIIC manual lists the tanks but does not describe their use).
- Pumps **[R]** ch. VI (C): main ballast pump 30/80 m³/h, trim pump 18/21.5 m³/h against
  105 m head. A Type II ballast pump: 42 m³/h at 20 m (`uboat-handling-other-types.md`).
  Pumping out 1 t takes about 1-3 min, and pump capacity falls with depth (higher head).

### Water density, temperature, salinity, compressibility

- The VIIC is neutral with empty regulating tanks in water of density 1.003; denser water
  needs regulating water taken in **[P]** §IX.1 pp. 90-91 (C). Atlantic water (about
  1.026) therefore needs about 865 m³ × 0.023 ≈ 20 t in the regulating tanks **[D]**, which
  their 24.6 m³ covers. Leaving the Baltic (about 1.005-1.010) for the Atlantic is a
  retrim of 15-20 t (L, **[D]**).
- Sea water density (UNESCO 1980, salinity 35, surface pressure) **[T]** (L): 1024.8 kg/m³
  at 20 °C, 1026.0 at 15 °C, 1027.7 at 5 °C; one unit of salinity adds about 0.78 kg/m³.
  Crossing a thermocline from 15 °C into 5 °C water makes a VIIC about
  1.7 kg/m³ × 865 m³ ≈ 1.3-1.5 t **lighter** **[D]**: a boat trimmed above a strong layer
  can lie on it stopped (L).
- **Compressibility**: the pressure hull shrinks with depth (the boat gets heavier) and the
  water gets denser (the boat gets lighter). VIIC estimate **[D]**: pressure hull about
  4.7 m diameter, plate 16-22 mm **[R]** ch. VII; thin-shell strain ≈ 1.2 × 10⁻³ of volume
  per 100 m; pressure-hull volume about 475 m³ → about 0.4-0.6 t of buoyancy lost per
  100 m; water compressibility (4.4 × 10⁻¹⁰ /Pa) gives back about 0.4 t per 100 m on
  865 m³. Net: **at most a few hundred kilograms heavier per 100 m**, small next to
  thermal layers or fuel/torpedo use (U for the exact figure, L for the order of magnitude).

### Stability: GM surfaced, BG submerged

- Surfaced, transverse stability is the metacentric height **GM = KB + BM − KG**, with
  `BM = I_wp/∇` from the waterplane. Submerged there is no waterplane: stability is only
  **BG**, the height of the centre of buoyancy above the centre of gravity, and it is the
  same for roll and pitch **[T]** (L).
- VIIC **[P]** §A.2g pp. 9-11 (C): absolute values were secret; stability ratios surfaced
  trim A : trim B : submerged : diving = 5 : 4 : 3 : 2 (least while diving, when the tops
  of the MBT and fuel tanks pass the surface, i.e. large free surfaces); surfaced
  longitudinal GM about the ship length; submerged longitudinal stability equals the
  transverse.
- Type XXI surfaced GM at least 290 mm, rolling pronounced (`uboat-handling-other-types.md`).
- Why the surfaced boat rolls more and quicker than the submerged one: the narrow
  waterplane (beam 5-7 m) gives a small BM, and the low freeboard puts the deck edge under
  water early; the waves' slope excites roll directly at the surface and decays as
  `exp(−k·z)` below **[T]** (L).
- Typical WWII values (U): surfaced GM 0.3-0.9 m, submerged BG 0.2-0.5 m. With the
  manual's 5 : 3 ratio a surfaced GM of 0.9 m means a submerged BG of about 0.55 m.
- Roll period `T ≈ 2π·k/√(g·GM)` with `k ≈ 0.35-0.45·B` (added inertia included) **[T]**.
  VIIC numbers **[D]**: surfaced (GM 0.5-0.9 m) 4.5-6 s; submerged roll with BG 0.35-0.55 m
  6-8 s; submerged **pitch** (k ≈ 0.25 L ≈ 17 m) 45-60 s: the hydrostatic pitch stiffness of
  a submerged boat is tiny, so pitch is set by the planes and trim, not by buoyancy.
- **Free surface**: a partly filled tank or flooded compartment lowers the effective GM by
  `ρ·i/Δ` (i the second moment of the free surface's area about its own centreline)
  **[T]** (L). It matters most during the dive (half-full MBT) and in a flooded boat.

### Flooding and loss of buoyancy

- Surfaced, flooding first eats the reserve buoyancy (the boat settles and trims); with
  99 t reserve a VIIC survives about 99 t of water in intact trim **[D]**.
- Submerged, any water taken in makes the boat heavy one for one. The boat holds depth only
  while dynamic lift (hull at a bow-up angle plus planes, growing with speed squared)
  carries the excess, or while pumps and blowing remove it (L). A slightly heavy boat at
  silent speed sinks.
- Blowing MBT at depth: the HP air reserve of the VIIC is 3900 litres at 205 atm **[P]**
  §VIII.3c p. 86 (C), about 800 m³ of free air. At depth it fills only
  `800 m³ / (1 + d/10)` **[D]**: 360 m³ at periscope depth, 133 m³ at 50 m, 73 m³ at 100 m,
  38 m³ at 200 m, against 103.6 m³ of MBT. A full blow from 100 m does not empty all the
  tanks at first, but the air expands as the boat rises (if the vents stay shut), so the
  ascent speeds up (L). The diesel compressor delivers 2 m³/min at 205 atm **[R]** ch. VI
  (C); read as intake air, a full recharge takes about 6-7 h (U, **[D]**).
- Surfacing finishes with **diesel exhaust blowing** at about 0.5-0.6 atm, engines at
  300 rpm or more **[P]** pp. 82-86, **[R]** ch. VI (C): HP air only brings the boat up; the
  exhaust slowly completes the blow, so the boat rides low for some minutes after
  surfacing (L).

## 2. Resistance and propulsion

### Surfaced

- Total resistance = frictional (ITTC 1957 line `C_F = 0.075/(log₁₀Re − 2)²` on the wetted
  area) + form + **wave-making** + appendages **[T]** (L). Wave resistance rises steeply
  from Froude number `Fn = v/√(gL)` about 0.3; near 0.4 the transverse wave equals the hull
  length ("hull speed") and power climbs very fast **[T]**.
- U-boats run surfaced at flank near Fn 0.33-0.34 (IIA 13 kt on 40.9 m, VIIC 17 kt on
  67 m, IXC 18.3 kt on 77 m) **[D]**: wave making is significant but not yet the wall;
  the "hull speed" at Fn 0.4 is 15.6 kt (II), 20 kt (VII), 21 kt (IX) **[D]**.
- A submarine bow shaped for submerged running makes a large bow wave surfaced **[BE]** (L).
- Range data give the power-speed exponent `P ∝ vⁿ` **[D]**: IXC 11400 mi at 12 kt and 5100 mi
  at 18.3 kt (`uboat-handling-other-types.md` [C]) → fuel per mile ratio 2.24 →
  n ≈ 2.9; XXI planning table 14000 nm at 10 kt, 5000 nm at 14 kt → n ≈ 4.1 (the XXI's
  surfaced form was poor). The usual cube law (`n = 3`, quadratic drag) is a fair fit for
  the VII and IX over their working range (L).
- Speed is close to proportional to shaft rpm (constant slip) **[P]** p. 14 (C, **[D]**):
  VIIC surfaced 180 rpm 7.2 kt and 471 rpm 17.7 kt (kt/rpm 0.040 and 0.038); E-motors 55 rpm
  1.5 kt to 285 rpm 8 kt (0.027 and 0.028; the column read as submerged, L).
- Head seas cost a lot: U-570 rode a heavy swell comfortably but had to reduce speed
  considerably; the bridge was very wet in short seas **[R]** (C).

### Submerged

- No free surface → no wave resistance once deeper than about 3-4 hull diameters; shallower
  the hull and especially the tower make waves before anything breaks the surface **[BE]**
  (L). Near the surface the resistance equals the deep value below Fn about 0.23, rises
  6-18 % by Fn 0.26 and up to 3.3-3.7 times by Fn 0.5 **[BE]** (L).
- Submerged resistance = friction (60-70 % on a modern hull) + form (15-20 %) + appendages
  **[BE]**. A modern breakdown of effective power (Burcher and Rydill via **[BE]**): bare
  hull 68.5 %, bridge fin 7.9 %, stern horizontal planes 7.7 %, stern vertical surfaces
  7.2 %, bow planes 3.5 %, sonar fairing 2.9 %, keel 6.1 % (L). WWII boats with their
  free-flooding casing, limber holes, guns, railings and net cutters were far worse:
  VIIC at 7.6 kt on 750 hp gives `C_T ≈ 4-5 × C_F` **[D]** (U for the exact factor, L that
  it is several times a clean hull).
- The free-flooding casing, keel and tank spaces carry their water with the boat: a VIIC
  moves about 1070 t submerged (total displacement, `uboat-types.md`) against 865-883 t
  of pressure hull and tanks. Surge added mass of a slender body of revolution is only
  2-5 % **[T]** (L). Effective submerged mass ≈ 1.2-1.3 × submerged displacement **[D]**.
- Diesel surfaced, electric submerged; diesels need air (snorkel from 1943-44). Boats
  dived on the E-motors at once (the diesels are declutched and their air valves shut as
  the dive starts) (L).

### Acceleration and coasting

- With thrust balancing quadratic drag `κ·v²` at the ordered speed, the time to 90 % of
  speed from rest is `atanh(0.9)/(κ·v)` and the time to coast from `v₀` to half is
  `1/(κ·v₀)` **[T]**. VIIC with η = 0.6 (`documentation/simulation/README.md`) **[D]**: surfaced
  about 65 s to 90 % and 45 s from flank to half speed; submerged about 64 s / 43 s
  (longer with the entrained water). No historical acceleration or stopping figure found
  (U).
- Propeller thrust at constant rpm falls as the boat speeds up (thrust coefficient falls
  with the advance ratio); at rest ("bollard") it is roughly 1.5-2 times the thrust at
  the design point, and a propeller running astern while the boat still goes ahead gives
  high braking thrust **[T]** (L). Astern efficiency is lower than ahead. VIIC astern rpm:
  E-motors to 250, diesels to 400 **[P]** p. 14 (C).

### Battery

- Lead-acid capacity falls with the discharge current (**Peukert**: `t = H·(C/(I·H))^k`).
  U-570 (VIIC) battery **[R]** ch. VI (C): 8020 Ah at the 8-hour rate, 7375 Ah at 5 h,
  5650 Ah at 1.5 h. Fitted exponent **[D]**: k ≈ 1.21 (8 → 5 h), 1.26 (8 → 1.5 h); take
  **k ≈ 1.25**. Cell temperature rose 6 / 12 / 32 °F at those rates **[R]**.
- Endurance against speed has two parts: propulsion power ∝ v³ and a constant **hotel load**
  (lights, gyro, pumps, ventilation, heating). IXC: 128 mi at 2 kt (64 h), 63 mi at 4 kt
  (16 h), "one-hour rate" 7.3 kt (`uboat-handling-other-types.md` [C]). A cube law alone
  would give 128 h at 2 kt; the hotel load explains the 64 h (L, **[D]**). XXI planning
  table 6 → 16 kt: hours ∝ v^−3.45 **[D]**, i.e. power ∝ v³ with k ≈ 1.15.
- Charging: about 7 h normal (IXC, US comparison), about 6 h from nearly flat, about 2 h if
  little was used; XXI 4-5 h (`uboat-handling-other-types.md`). Charging currents up to
  about 415 A at the end of a VIIC charge **[P]** §VIII.2a p. 81 (C), so the last part of a
  charge is slow (gassing; constant-voltage finish) (L).
- Air limits submerged time too: oxygen and CO₂ absorbent for 72 h **[P]**
  (`uboat-performance.md`).

### Snorkel

- VII and IX: at most about 6 kt snorkelling, or the mast could break; the float valve shut
  the head in waves and the diesels then drew air from the boat (pressure drop, ear pain)
  (`uboat-equipment.md`). The mast and its spray make a wake and a radar echo.
- Surface-piercing masts run at very high Froude numbers on their own small size (Fn > 2)
  and make steep, breaking local waves and noise **[BE]** (L).

## 3. Manoeuvring

- **Rudder force** `F = ½ρ·A_R·v_R²·C_L(α)`, `C_L` rising about linearly to 30-35°, then
  stalling; `v_R` includes the propeller race, so a rudder behind the screws bites even
  at low speed when the screws turn **[T]** (L). VIIC twin rudders 2 × 2.75 m², hard over
  32-35° (`uboat-performance.md`).
- **Nomoto first order** `T·ṙ + r = K·δ` with `K = K′·u/L`, `T = T′·L/u` (K′, T′ about
  constant for a given hull and Froude number) **[T]** (L). The steady turning diameter in
  ship lengths `D/L = 2/(K′·δ)` is then speed independent; real surfaced hulls turn
  slightly wider at speed (wave making), as the VIIC trials show (270 m at full, 230 m at
  slow) (C, `uboat-performance.md`).
- Submerged VIIC at 32°, port: 280 / 260 / 225 / 205 / 180 m at AK / GF / HF / LF / KF
  (`uboat-performance.md`, C), which by the E-motor table **[P]** p. 14 are about 8 / 7 /
  4.5 / 3 / 1.5 kt **[D]**: submerged the circle shrinks markedly at low speed, more than
  surfaced (ratio 1.56 over the speed range, against 1.17 surfaced). To starboard at AK
  250 m. Check of the times: the "1 min 10 s to the reciprocal heading" fits the surfaced
  case (π × 135 m at about 7 m/s in the turn ≈ 60 s plus the transient), not the submerged
  one (about 140 s at 3 m/s), which supports reading those times as surfaced **[D]**.
- **Speed loss in turns**: the hull runs at a drift angle and the drag grows; ships lose
  25-50 % in a hard-over turn **[T]** (L); the VIIC rpm dropped in the turn (C).
- **Drift angle and pivot point**: in a steady turn the stern skids out; the point with no
  sideways velocity (pivot point) lies about 0.2-0.35 L abaft the bow; drift angles of
  10-15° in tight turns **[T]** (L).
- **Heel in turns** **[T]** (L):
  - Surfaced: the centrifugal force acts at G, the water's lateral force at about half the
    draught. Steady heel `tan φ ≈ (V²/(g·R))·(KG − T/2)/GM`: **outward**. A boat with G
    near half its draught heels very little. (Ships also heel briefly inward when the
    rudder is put over.)
  - Submerged: the lateral force acts on hull and tower, above G (the tower is a large
    side area high up): the boat heels **inward**, `φ ≈ (V²/(g·R))·z_L/BG` with `z_L` the
    height of the lateral centre above G. With BG small the heel can be large; at high
    speed the tower's lift also pitches the stern down and the boat loses depth and speed
    (**snap roll**; a problem of fast post-war boats with big sails) **[PY]** (C for the
    description; their numbers concern a 1950s nuclear boat). A WWII boat at 7-8 kt heels
    only about 1° **[D]**; a XXI at 15-17 kt more (U).
- **Stopping**: full astern from full ahead; no U-boat figure found (U). Rudder limits
  astern on the VIIC: 10° at AK, 15° at GF, 32° slower **[P]** p. 18 (C) (large astern
  rudder angles at speed overload the gear).
- Turning was no better than British S-class boats; twin rudders noted **[R]** (C).

## 4. Depth control

- **Dive sequence** (L; German practice from **[I]**, the manual's timing fields are empty):
  alarm, diesels stopped and declutched, E-motors full ahead, vents opened (German MBTs
  flood through open bottoms as soon as the vents open), bow planes hard down, stern
  planes down then eased; negative tank flooded on a quick dive and blown at about
  periscope depth; then trim and catch the depth.
- Times to periscope depth (13 m): about 30 s (500-ton VII), 40 s (740-ton IX), 45 s
  (1200 t), 60 s (1600 t); extra gun platforms slowed it **[I]** (C). Individual boats
  25-45 s (`uboat-handling-other-types.md`).
- **Angles**: about 2° rising to 10° as the bridge screen dips, then 12-15° down normally,
  up to 30° in a crash dive (45° reported); depth change about 0.46 m/s once under **[I]**
  (C). A hull going down at 12-15° at 2 m/s (4 kt) sinks at 0.41-0.52 m/s **[D]**: the
  quoted rate matches about 4 kt.
- **Planes** **[T]** (L): the planes mostly set the **pitch angle**; the hull at an angle
  makes most of the lift. Plane force ∝ u², so at low speed the planes cannot overcome the
  hydrostatic pitch stiffness `m·g·BG`: the achievable angle grows like u² until it
  reaches the angle limit. VIIC estimate **[D]** (stern planes 2 × 2.25 m², lever about
  30 m, 25°, BG 0.35 m): about 2° at 2 kt, 4° at 3 kt, 7° at 4 kt, 15° at 6 kt; vertical
  speed `u·sin θ` 0.03 / 0.1 / 0.26 / 0.8 m/s (U for the values, L for the u² trend).
  Below a **critical (reversal) speed** of a knot or two the stern planes even act the
  wrong way on depth (their direct lift beats the pitch they cause) **[T]** (L).
- VIIC plane limits: forward ±30°, aft 25° up / 35° down; aft planes 2 × 2.25 m², forward
  2 × 2.40 m², electric or hand drive **[P]** §VI.1c p. 69 (C). XXI: hard to hard in 6 s
  (`uboat-handling-other-types.md`).
- **Trim and hovering**: depth keeping at low speed needs exact trim (weight and its
  fore-and-aft balance), corrected by moving water between trim tanks and pumping
  regulating tanks; flooding MBT 5 put the bow down by up to 61 cm surfaced **[P]** §IX.2a
  (C). Stopped submerged a boat drifts up or down slowly at a rate set by its out-of-trim
  weight and cross-flow drag: 1 t out of trim → about 0.2 m/s, 5 t → 0.5 m/s, 20 t →
  1 m/s for a VIIC (cross-flow drag coefficient 1 on L × B) **[D]** (U). WWII boats had no
  automatic hovering gear (L).
- **Stern-heavy / bow-heavy**: an out-of-trim moment gives a steady pitch angle
  `θ = M/(m·g·BG)`; a 1 t imbalance 20 m from the centre pitches a VIIC about 4° at
  rest **[D]** (L), trimmed out by the planes at speed.
- **Surfacing**: planes to rise, bow up 5-10°, HP air into the MBT (or only some tanks),
  then exhaust blowing (above) (L). Surfacing rate about 0.46 m/s **[I]** (C).
- **Periscope depth in waves** **[S]** (L): near the surface waves exert an oscillating
  heave force and pitch moment (first order, decaying as `exp(−k·z)`) and a steady
  second-order **suction force upward**, decaying about as `exp(−2k·z)`, plus a bow-down
  moment; in calm water too the heave force points to the surface at non-dimensional
  depths of about 1.4-3 diameters. The boat must be trimmed heavy to hold periscope depth
  in a seaway; too heavy and it sinks out when the sea eases; too light and it broaches.
  The VIIC's periscope depth was a keel depth of 12.0-14.8 m depending on the periscope
  (`uboat-performance.md`).

## 5. Seakeeping

- Linear wave theory **[T]** (L): deep-water dispersion `ω² = g·k`, wavelength
  `λ = g·T²/(2π)`; orbital motion and pressure decay as `exp(−k·z)`; each component decays
  with its own wavenumber, so a sea is filtered towards its longest waves with depth. For
  a fully developed sea the peak wavelength is about 20 m at 5 m/s wind (decay 1/e in
  3 m), 80 m at 10 m/s (13 m), 200 m at 15 m/s (32 m) **[D]**.
- Second-order suction (above) decays twice as fast (`exp(−2k·z)`).
- Natural periods **[T]**: heave `2π√((m + a₃₃)/(ρ·g·A_wp))`, pitch
  `2π√((I + a₅₅)/(ρ·g·I_L))`, roll above. A submerged boat has **no heave restoring
  force** (neutral buoyancy, no waterplane): it moves with the attenuated orbital motion;
  its roll and pitch stiffness is `m·g·BG`.
- Waves longer than the hull pitch and heave the boat bodily; shorter ones average out
  along it **[T]** (L).
- **Green water and wetness**: VIIC deck about 1.3 m and tower top about 4.7 m above the
  waterline (`uboat-performance.md`): the deck is awash in moderate seas and the bridge
  wet in short seas **[R]** (C).
- **Speed loss in head seas**: added resistance in waves ∝ H² and falls with length;
  voluntary speed reduction to save the boat and lookouts **[T]**, **[R]** (L).
- Boats rode out heavy weather submerged; motion at 50-100 m was small (L; see
  `weather-and-sea.md` for operational limits).

## 6. Effects for visuals and sound

- **Kelvin wake**: half-angle 19.47° at moderate Fn (narrower above Fn ≈ 0.5); transverse
  wavelength `2π·v²/g` (49 m at 17 kt, 10 m at 8 kt) **[T]** (L). At Fn 0.34 the VIIC's
  transverse wave is about 0.73 L long, with a crest near the stern.
- **Bow wave** rises to the order of the stagnation head `v²/(2g)` (3.9 m at 17 kt, 0.8 m
  at 8 kt) times a hull-form factor below 1 **[T]** (L, factor U).
- **Periscope / snorkel feather**: spray and wake of a mast scale with `v²/(2g)` (0.2 m at
  4 kt, 0.9 m at 8 kt): visible at speed, which is why the periscope was used at low
  speed (L). A shallow fast hull raises a hump on the surface (Bernoulli) before anything
  breaks it **[BE]** (L).
- **Noise**: radiated propeller noise rises steeply with speed (of the order of
  50-60·log₁₀(v) dB) and jumps when the blades cavitate **[T]** (Ross; L). Cavitation
  inception happens when the cavitation number `σ = (p_atm + ρ·g·d − p_v)/(½ρ·V_tip²)`
  falls below the blade's inception value: the cavitation-free tip speed grows as
  `√(10.1 m + d)`: relative to the surface, × 1.5 at 12 m, × 1.7 at 20 m, × 2.4 at 50 m,
  × 3.3 at 100 m **[D]**. Going deeper allows more speed silently (L).
- Most VIIC auxiliaries were resiliently mounted against noise; the HP compressors and
  ballast/trim pumps were not **[R]** (C): pumping is a noise source.

## Gaps and conflicts

- No historical figures found for: GM/BG absolute values (secret in **[P]**), MBT flooding
  and venting times, acceleration and stopping, surfaced roll period, plane put-over times
  of the VII, VIIC battery capacity per rate beyond **[R]**, normal (non-crash) dive time.
- Negative tank volume: 2.07 m³ each and 1 m³ each in two places of **[P]**.
- The E-motor speed table **[P]** p. 14 has two columns (10.5 / 8 kt at AK); which is
  surfaced on E-motors and which is submerged is read from the U-570 8 kt submerged
  figure (L).
- Not read: Renilson's and Burcher and Rydill's chapters online (cited from memory as
  **[T]**); the fleet-submarine manual on the maritime.org site (server timeouts).
