# Type VIIC handling and diving (history)

| | |
|-|-|
| **Status** | Historical reference; not knowledge about the original |
| **Provenance** | All accessed 2026-12-12 (ADR 0012). **[P]** "Preliminary U-boat Information for U-boat Type VIIC" (German navy instruction, in force from 1940-07-15; English translation hosted by the U-boat Archive), `https://uboatarchive.net/Manual/Manual.htm`, sections and pages as given below. **[I]** "Interrogation of U-Boat Survivors, Cumulative Edition", chapter IV "Diving" (British, wartime; it cites C.B. 4050 of June 1942), `https://uboatarchive.net/KTB/KTBNotesDivingCumulativeEdition.htm`. **[R]** Admiralty "Report on U-570 (H.M.S. Graph)", C.B. 4318, January 1943, `https://uboatarchive.net/U-570/U-570BritishReport.htm`. **[N]** U-boat Archive "Terms and Notes: Diving and Depth", `https://uboatarchive.net/KTB/KTBNotesDiving.htm`. **[B]** uboat.net Type VII page (see `uboat-types.md`). Read by fetch tools; figures as the sources give them, text in our own words. |

## Turning and rudder

- Surfaced turning-circle diameters, trim condition A **[P]** §A.I.6(c) p. 17, by engine
  setting AK (full, 471 rpm) / GF / HF / LF / KF (slow, 180 rpm): at 32° rudder 270 / 265 /
  253 / 245 / 230 m; at 25° 350 / 310 / 290 m (first three settings); at 15° 530 / 475 /
  440 m. Condition B at 32°: 286 / 280 / 270 / 265 / 253 m.
- Submerged at 32° (p. 18), AK to KF: to port 280 / 260 / 225 / 205 / 180 m; to starboard
  at AK 250 m. The rpm is the one on entering the turn; it drops in the turn.
- Time to the reciprocal heading with the rudder hard over (p. 18), surfaced trim A: AK
  1 min 10 s, GF 1 min 11 s, HF 1 min 17 s, LF 1 min 33 s, KF 2 min 23 s.
- Rudder put-in times (p. 19, a table headed "astern" running, at 100 rpm): 32° in 7.3 s,
  30° 6.8 s, 25° 5.8 s, 20° 4.8 s, 15° 3.8 s, 10° 2.8 s (about 4.4°/s for the full throw).
- Rudder limits **[P]** p. 68 §A.VI.1(b): two main rudders of 2.75 m² each, 33° under
  electric drive, 35° by hand. Dive planes (p. 69): forward ±30°, aft 25° up / 35° down.

## Diving

- Crash-dive time to periscope depth (13 m), "500-ton" boats (Type VII) with the original
  bridge: about 30 s; 740-ton (IX) about 40 s, 1200-ton about 45 s, 1600-ton about 60 s.
  Extra anti-aircraft bandstands made it materially slower **[I]**.
- Dive angles **[I]**: about 2° rising to 10° as the bridge screen dips, then normally
  12–15° down (up to 45° reported after full submersion). Depth change once submerged
  about 1.5 ft/s (≈ 0.46 m/s). **[N]**: initial angle 4–7°, normal 12–15°, up to 30° in a
  crash dive; surfacing about 1.5 ft/s.
- Depths **[P]** §A.I.5(c) p. 15: construction depth 100 m, pressure-dock test 105 m.
  **[I]**: boats tested to 90 m in the Kiel pressure dock; most commanders went to 200 m at
  most under attack; one boat reached 340 m involuntarily and survived. **[B]** prose:
  about 100 m operational, 200 m crush.
- Periscope depth **[R]** chapter VII: keel draught at periscope depth 48 ft 6 in (14.8 m)
  with the forward periscope, 39 ft 6 in (12.0 m) with the after one. **[P]** p. 2: attack
  periscope extended, top 14.66 m above the keel.
- Ballast tanks **[N]** (after the Admiralty report): main ballast tank 1 31 t, 3 (internal)
  47.75 t, 5 25.3 t, saddle tanks 2 and 4 about 11–13.5 t each (also used for fuel);
  reserve buoyancy 99 t with fuel in 2 and 4, 144 t with them as ballast. No flooding or
  venting times found.

## Speeds, heights, battery

- Surfaced speed table **[P]** p. 14 (trim A / B): AK 471 rpm 17.7 / 17.5 kn, 3 × AK 480 rpm
  18.1 / 17.9 kn, HF 12.4 / 12.0, KF 7.2 / 7.0. **[R]**: 18.8 kn maximum surfaced, 8 kn
  submerged.
- Heights above the keel **[P]** p. 2: upper deck 6.0 m, conning-tower top 9.40 m; with the
  historical draught 4.74 m **[B]** the deck is about 1.3 m and the tower top 4.7 m above
  the waterline.
- Battery **[R]**: two sections of 62 cells, about 8000 Ah at the 8-hour rate. Submerged
  endurance 80 nm at 4 kn **[B]** (about 20 h). No historical recharge time found.
- Air **[P]** pp. 84–85: oxygen and CO₂ absorbent for 72 h submerged.

## Compared with the data

Data values (`../content/units/submarines.md`) win; history only fills values the data lacks.

- **Used by OpenSH** (no data value): hard-over rudder 32°, rudder rate 32° in 7.3 s,
  turning circles 270 m at full and 230 m at slow and the times to the reciprocal heading
  (70 s, 143 s) as the turning calibration (the model gives the stock VIIC 269 m / 68 s and
  231 m / 145 s), tower top 4.7 m above the waterline.
- Crash dive: the stock manual's 27 s to periscope depth is kept; history (about 30 s, 25–30 s)
  agrees.
- Periscope depth: data 12 m keel depth vs historical 14.8 m (forward periscope).
- Max depth: data 300 m vs historical 100 m design, 200 m in practice.
- Model differences: submerged turning circles use the surfaced calibration (about 230 m at
  7.6 kt vs history 280 m at AK to 180 m at KF). Submerged depth change: the model gives the
  historical 0.46 m/s at 3 kt (0.54 m/s at 4 kt, 0.69 m/s at standard 6.1 kt); the source
  states no speed, so the model is kept (`documentation/simulation/physics.md`, physics).
