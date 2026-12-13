# German U-boat torpedoes G7a and G7e (history)

| | |
|-|-|
| **Status** | Historical reference; not knowledge about the original |
| **Provenance** | All accessed 2026-12-12 (ADR 0012). **[T]** uboat.net "Torpedoes", `https://uboat.net/technical/torpedoes.htm`. **[C]** uboat.net "The torpedo crisis", `https://uboat.net/history/torpedo_crisis.htm`. **[W]** Wikipedia "G7a torpedo", `https://en.wikipedia.org/wiki/G7a_torpedo` (figures without inline citations; its bibliography lists Bekker, Blair, Rössler and German manuals). **[R]** Admiralty "Report on U-570 (H.M.S. Graph)", C.B. 4318, 1943, `https://uboatarchive.net/U-570/U-570BritishReport.htm`. **[H]** Hezlet, *British and Allied Submarine Operations in World War II*, ch. XXXIII, `https://www.rnsubmusfriends.org.uk/hezlet/volume1/chapter33.htm`. **[E]** Wikipedia "G7e torpedo", `https://en.wikipedia.org/wiki/G7e_torpedo` (accessed 2026-12-12; few inline citations, cites Rössler and Morgan). Text in our own words. |

## Speeds, ranges, warhead

| | Speed / range settings | Source |
|-|-|-|
| G7a (T I, steam, wake) | 44 kn 6 km, 40 kn 8 km, 30 kn 14 km | [T] |
| G7a | 44 kn 5 km (not used by U-boats), 40 kn 7.5 km, 30 kn 12 km | [W] |
| G7e (T II, electric, no wake) | 30 kn 5 km preheated, 28 kn 3 km cold | [T] |
| G7e T IIIa | 30 kn 7.5 km preheated, 28 kn 4.5 km (50 % larger battery) | [T] |

- Warhead about 280 kg (all U-boat torpedoes, 53.3 cm) **[T]**; **[W]**: 280 kg (250–300),
  length 7.16 m, 1538 kg.
- Depth setting: 0–12 m in 0.5 m steps on the captured VIIC **[R]**; **[W]**: 1–12 m with
  one depth mechanism, 1–15 m with a later one.
- Gyro angle: 0–90° either side in 1° steps **[R]**; ±90° for the GA VIII gyro **[W]**.
- Salvo interval: 2.5 s local firing; an order not to fire salvos at less than 8 s **[R]**.
- Arming distance of the Pi 1 / Pi 2 pistols **[W]**: set by the arming impeller: 100 m
  (shore batteries), 150 m (U-boats), 300 m (surface ships). Contact firing needs at least
  16° impact angle.
- Tube reload time: no figure found in an allowed source.

## Failures

- 1939–40 **[C]**: magnetic pistols fired early (e.g. three premature detonations against
  one carrier in September 1939); impact-pistol salvoes also failed. In the Norwegian
  campaign 30–35 % of the torpedo attacks failed. The G7e ran about 6 ft (≈ 1.8 m) deeper
  than set (leaking balance chamber, raised by boat air pressure after long dives; found in
  January 1942). From 1940-04-11 magnetic firing was restricted; a new pistol that worked
  both magnetically and on contact came in December 1942.
- Single actions **[C]**: 1939-09-17 three magnetic-pistol torpedoes against a carrier,
  all premature; 1939-10-30 three impact-pistol hits on a battleship, all failed;
  1940-04-15 eight impact-pistol shots at stationary transports in a fjord, all failed;
  1940-04-19 two shots at a battleship, both failed. From late April 1940 magnetic firing
  was used again except near the fjords, where magnetic disturbance caused prematures.
  An inquiry commission was set up in mid-April and reported in late July 1940. The
  balance-chamber pressure fault was found on 1942-01-30 (about half the torpedoes checked
  in port had it) and summarised in a memorandum of 1942-02-09. Of the ships sunk
  January–June 1942, only about 40 % went down to a single torpedo.
- **[E]**: the magnetic pistol was sensitive to vibration on the run and to geomagnetic
  variation at high latitudes; it fired early or not at all; contact firing only was
  ordered for the G7e; the contact pistol also failed (two hits broke up, one did not
  explode against a battleship); the faults were "mostly solved" by the end of the
  Norwegian campaign, the crisis lasted to the end of 1941; the December 1942 pistol was
  much more reliable. No failure rates are given ([C] gives none per year either).
- Comparison **[H]**: British submarine torpedoes 1940s had a defect rate of about 2.2 %
  (107 of the torpedoes fired).

## Compared with the data

Stock `Torpedo.sim` (read from the data, `../../documentation/simulation/weapons.md`, Weapons): G7a
30 kn 12 500 m, 40 kn 7500 m, 44 kn 5000 m (between the two histories; data wins); G7e T II
28 kn 3000 m (the cold setting), T III 30 kn 5000 m; gyro limit 135° (history 90°; GWX 90°);
default depth 4 m; the manual's depth dial 0–25 m (history 0–12 / 15 m). **Used by OpenSH**
(no data value): arming distance 150 m; the dated failure periods and the 1.8 m depth error
of `weapons::reliability` (`../../documentation/simulation/weapons.md`, "Pistols and failures"):
rates per torpedo of 30 % to mid-1940 read from the Norwegian figure, later rates guessed
between that and the British 2 %; the 16° impact angle; prematures worse at high
latitudes.
