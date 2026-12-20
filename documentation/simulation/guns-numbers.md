# Guns: numbers (tests, real data, rates of fire)

Part of [guns.md](guns.md): the figures the gun tests print and what to measure.

The figures below predate ships' hit points from their hull records, shells on a ship's
flotation zones and the uncapped shell wear on the boat (the "stopgap" they name is gone):
they are to be measured again.

Numbers. Synthetic (`tests/it/guns.rs`): stand-in 8.8 cm against a stopped 78 m merchant
(2300 t) broadside at 1.5 km: 52–71 rounds, nearly all hits, sunk after 3.5–5 min; a 4-inch
on a stand-in escort against a stopped surfaced boat at 1.5 km, 5 min, 10 seeds: 69 hits in
294 rounds (at 3 km the laying on the tower gives about 1 hit in 270).
Real data (`real_combat`): stock Type VIIC 8.8 cm (750 m/s, 2 km in 2.9 s, a round every
4 s; stocked from `Basic.cfg` with 40 AP / 160 HE / 40 star, the gun's own magazine has
AP 120 / AA 40 / star 5 and no HE) against the stock C2 freighter (`KLS`, 140 m, 6200 t)
stopped broadside: at 1.5 km 130–139 rounds, 123–129 hits, sunk after 9 min; at 3 km
178–200 rounds, 123–135 hits, sunk after 12–23 min (before the `Basic.cfg` stock, with AP
only: 160 hits and 31–40 min at 1.5 km). Historical: a 8.8 cm gun action
against a lone merchant of 2000–6000 GRT took some 30–150 rounds and often an hour or
more, and was sometimes finished with a torpedo. The 1942 Type VIIC fit loads in all three
sets (8.8 cm plus two 2 cm). Stock missions: 278 of 344 units carry guns, OAE 107 / 137,
GWX 2472 / 2959.

Shelling of the boat (`tests/it/shelling.rs`, synthetic 4-inch on a C2-sized merchant at
900 m, 10 min, 4 seeds, default veteran crew): afloat at 6 min; a boat still afloat at 10 min
is level with no compartment destroyed (one seed of four is lost between 6 and 10 min, which
is judged right against a veteran crew). Real data
(`real_shelling_slow_ten_minutes_at_900_m`, seeds 1–4, the slice's VIIC and C2, stopped broadside
at 900 m, the boat surfaced and stopped; the C2 sees the boat, is alerted about 15 s in and
makes 7 kt 60 s later; a stock C2 has no gun in its `.eqp`, so the stock Liberty's 4.7-inch
stands in (one deck gun); each boat with its set's
compartment hit points, hull armour and hull points). Times are the first hit / first leak /
first casualty; then integrity, flooding and men down at 3, 5 and 10 min:
- stock (armour 100; the 4.7-inch's effect 12–30 never reaches it): 67–73 rounds, 7–8 hits,
  first hit 54–126 s, no leak, men down on 3 of 4 seeds (bridge and deck crews); integrity
  1.00 throughout.
- OAE (armour 40; 5-inch AP 35–400, HE 80–250, 3-inch AP 10–250, 20 mm 5–40): 1770–1900
  rounds, 89–118 hits; first hit 19–38 s, leak 118–258 s, casualty 41–109 s; integrity
  0.66–0.81 at 3 min, 0.49–0.62 at 5 min, 0.12–0.41 at 10 min, afloat on every seed; held
  by the stopgap (without it sunk at 118–241 s).
- GWX (armour 40; 5-inch AP 20–80, HE 17–45, 3-inch AP 8–50, 20 mm 0.3–7): 1770–1850
  rounds, 101–133 hits; first hit 28–51 s, leak 119–239 s on 3 seeds, casualty 28–92 s;
  integrity 0.83–0.96 at 3 min, 0.69–0.87 at 5 min, 0.41–0.87 at 10 min; afloat. Lighter
  than the test's ceiling (its 20 mm never and its 5-inch only sometimes reach the armour).
- `real_shelling_dive_after_hits` (dive to 40 m at Standard 90 s in): stock 0–2 hits before
  she is under, OAE 24–29, GWX 17–29; every boat survives but one GWX seed (sunk at 575 s).
- With the crew-rated rate of fire and spread (first reading, since replaced
  by the crew table; the default rating 3 laid within 0.44 of `Max error angle`): stock 74–80
  rounds, 14–17 hits, integrity 1.00; OAE 917–1554 rounds, 202–264 hits, first hit 17–23 s,
  leak 68–141 s, integrity 0.65–0.79 at 3 min, 0.22–0.60 at 5 min, 0.00–0.22 at 10 min,
  **sunk at 342 s and 514 s on 2 of 4 seeds** (within the test's ceiling of not lost
  before 5 min, past the earlier "afloat on every seed"; the stopgap is not refitted); GWX
  1465–1498 rounds, 184–219 hits, integrity 0.83–0.96 / 0.59–0.77 / 0.22–0.50, afloat. Dive
  test: stock 3–4 hits before she is under, OAE 46–77 (one seed sunk at 227 s), GWX 35–53.
  The figures above are from before.
- With the crew table (default rating 3: skill 0.8, spread 0.2 of the
  angle, pause up to 0.4 of `Max fire wait`): stock 89–90 rounds, 22–29 hits, integrity
  1.00; OAE 895–1531 rounds, 338–558 hits, first hit 17–18 s, leak 39–109 s, integrity
  0.65–0.69 at 3 min, **sunk on every seed: 234, 263, 461, 491 s** (two before 5 min, the
  test's ceiling, so `real_shelling_slow_ten_minutes_at_900_m` fails on OAE; a
  loss after 6–9 min is judged right; the stopgap is not tuned to it); GWX 1100–1717 rounds, 416–506
  hits, integrity 0.70–0.77 / 0.50–0.59 / 0.05–0.25, afloat. Dive test: stock 5–10 hits
  before she is under; OAE 152–162, every boat lost after the dive (316–605 s; the test's
  "usually survives" fails); GWX passes.
- Unchanged by the equipment armour and the shared skill scale: the hull
  figures are the same to the round. The 20 mm never passes the hull armour (OAE effect
  5–40 against 40); every hull and leak loss comes from the merchant's 5-inch and 3-inch
  (in OAE seed 1, 49 such hits of 558), which a veteran crew now lays within 0.2 of the
  error angle.
- With the penetration rule for the hull (Armour above; before it the same
  run gave stock 1.00 throughout, OAE sunk at 234–491 s, GWX 0.05–0.25 at 10 min and
  afloat): stock 89–90 rounds, 22–29 hits, first leak 55–247 s, integrity 0.65–0.88 at
  3 min, 0.67–0.73 at 5 min, **0.51–0.62 at 10 min** (no flooding to speak of, afloat and
  level; below the test's 0.75 bar: the stock check fails); OAE
  661–1223 rounds, 229–473 hits, integrity 0.32–0.63 at 3 min, sunk at 205–452 s (seed 4
  at 205 s, 5 s inside the 210 s floor: fails); GWX 1029–1515 rounds, 394–486 hits,
  integrity 0.65 at 3 min, 0.45 at 5 min, 0.00–0.17 at 10 min, sunk on 2 of 4 seeds
  (522, 588 s). Dive test: stock 5–10 hits before she is under, the hull 0.85–0.94 (was
  1.00); OAE 153–157, every boat lost after the dive; GWX one seed afloat. Comparing `AP`
  with the level alone (no factor, tried first): stock 0.02–0.33 at 10 min and one seed
  sunk after the dive, OAE sunk at 191–218 s.
- With the silhouette aim and hit rules on top (a silhouette point per volley;
  tower and casing hits spare the hull): stock 89–90 rounds, 22–28 hits, integrity
  0.69–0.81 / 0.44–0.70 / **0.31–0.51** at 3 / 5 / 10 min, afloat, level; OAE sunk at
  106–121 s on every seed; GWX sunk at 240–302 s on every seed. Most hull loss now comes
  from rounds at and under the waterline (the vertical error σ ≈ 1.4 m at 900 m spills
  many aim points on the 1.3 m hull strip into the water: leaks, a *guess* to revisit).
  The checks fail on the stock 0.75 bar and the OAE 210 s / GWX 300 s floors.
- With the zones' flooding rule for waterline hits (Hits above) and the
  casing sparing the compartments: stock 89–90 rounds, 15–22 hits, **no leak on any
  seed**, integrity 0.71–0.86 / 0.50–0.77 / 0.40–0.65 at 3 / 5 / 10 min (all hull wear;
  below the 0.75 bar); OAE sunk at 106–122 s on every seed (one 5-inch hit at the
  waterline holes up to half a compartment: 0.1 × charge against 1000 points, past the
  0.01 `Critic Flotation`); GWX sunk at 266–354 s on every seed (below the 300 s floor on
  two). Dive test passes on every set; Dover (stock, 2 min) 2 hits, hull 0.861.
- With the hole made by the hit's own compartment damage (effect on the `HitPoints`
  scale, no extra factor) and casing hits no longer wearing a boat's hull points (they
  did, through the ships' structure branch): stock 89–90 rounds, 15–22 hits, no leak,
  integrity 0.94–1.00 / 0.94–0.96 / 0.88–0.96 at 3 / 5 / 10 min; OAE 937–1354 rounds,
  184–272 hits, first leak 22–51 s, sunk at 276–495 s on three seeds, afloat at ten
  minutes on one (0.22 integrity, 0.78 flooded); GWX 1696–1763 rounds, 273–324 hits,
  leaks from 52–184 s but never past the flooding mark, afloat on every seed (0.28–0.35
  integrity). All checks pass. Hits at the waterline are a minority (an OAE trace over
  four seeds: 33 of 234 hits, 1 in 7, land 0.2 m up or lower), but each holes a
  400-point compartment by up to about 0.6, so a pack boat floods only after several.
- With the AI surface guns' ranging (now the extra `ai_gunnery_warmup`), the AI's rounds
  decided against an outline when fired, the 0.8 m waterline band and casing hits reaching
  the deck gun and the rooms' gear but not the tower's: stock 89–90 rounds,
  8–14 hits, first damage 73 / 232 / 166 / 141 s, integrity 1.00 at 2 min on every seed,
  1.00 / 0.98 / 0.91 / 0.90 at 5 min, 1.00 / 0.90 / 0.82 / 0.84 at 10 min, no leak, afloat
  and level; the items reported are mostly the rooms' gear (fuel tank, batteries, diesels,
  pumps, tubes, radio, radar, hydrophone) and the compartments themselves, the tower's
  gear (periscopes, aerials, flak) from tower hits only (seed 1: five of six). OAE
  1010–1260 rounds, 218–254 hits, first hit 17–19 s (its 20 mm range at once), sunk at
  346–404 s on three seeds, afloat at 0.33 on one; GWX 1696–1763 rounds, 255–308 hits,
  first hit 28–43 s, integrity 0.30–0.41 at 10 min, afloat. Dive test: stock 0–1 hits
  before she is under, hull 1.00; OAE one seed lost; GWX none. All checks pass.
- Current rules: an AI ship's rounds fly as real shells against the target's hull parts,
  laid on a random point of her box with only the data's even error × (1 − skill) and the
  muzzle-speed spread (`guns.md`, "AI gunnery"). Not yet measured on the real data: the
  shelling figures above (first damage, hits, integrity) are owed again. Synthetic
  (`guns::tests::ai_rounds_fly_as_shells_and_strike_the_hull_they_meet`, the stand-in ship
  gun bow-on at 900 m from a stopped surfaced boat, 90 s): an elite crew strikes her with
  every round (11 of 11), a green one with none of 7.

Escort rates of fire (`real_gunfire_slow_escort_rates`: every escort class, cfg `UnitType` 3–4,
its 1942-06 fit, stopped broadside 900 m from the stopped, surfaced boat, 120 s; every
mount stays within its data's ceiling, fires at least the full loads the slowest (green)
crew would fire between its first and last round, and props fire nothing).
`real_gunfire_open_fire_distances` checks each set's `Sim.cfg` triples and that a
destroyer's light flak fires 300 m inside `[AI AA guns] Max fire range` and not 400 m beyond
it while the main guns fire at both (stock also at 1.5 km: main guns only).

With the crew table (default veteran crews, pause up to 0.4 of `Max fire
wait`): per mount stock 4.7-inch singles 11–12 rounds a minute, 4-inch twins 16–18; OAE
4-inch twins 21–25, 4.7-inch twins 17.5, 5-inch singles 6; 20 mm stock 75–248, OAE 243–365,
GWX 143–235; 2-pdr quadruples 107–224; 40 mm twins 61–124. Whole ships: stock 185–1077
rounds a minute (8.7 rounds/s, up to 48 in one second); OAE 18–1151 (6.7, up to 37); GWX
5–1802 (7.0, up to 66). `real_gunfire_open_fire_distances` with the boat stopped: stock and
OAE escorts see her and fire as at 6 kn (fewer rounds); the GWX destroyer does not see a
stopped boat at 3.2 or 3.9 km and fires nothing (ships fire only at what their lookouts
hold).

With the first reading of the rate model (default crews): stock 4.7-inch singles 9–11 rounds a
minute, 4-inch twins 13–15; OAE 4-inch twins 20–22, 4.7-inch twins 16–18, 5-inch singles
(Type 34) 5; GWX alike. Light flak fell most: 20 mm stock 68–194, OAE 147–313 (GE
quadruples), GWX 127–206; 2-pdr quadruples 82–207; 40 mm twins 50–110. Whole ships: stock
154–937 rounds a minute (7.5 rounds/s on average, up to 48 in one second); OAE 15–1015 (6.0
rounds/s, up to 36); GWX 4–1545 (6.0 rounds/s, up to 65). Before the rate model (the pause
drawn up to `Max fire wait` including the reload, no volley cap), per mount, rounds a minute: stock 4.7-inch singles 8–9 (data 3 s a round), 4-inch
twins 13–15; OAE 4-inch twins (Hunt, `4inMk19`: clip 2, 1 s + 2 s) 21–23, 4.7-inch twins
19, 5-inch singles (Type 34, 10 s) 6.5; light flak 20 mm 260–330, 2-pdr quadruple 320, 40 mm
twins 90. Whole ships: stock 257–1188 rounds a minute (16 classes, 10 rounds/s on average,
up to 60 in one second); OAE 20–1475 (23 classes, 8.4 rounds/s, up to 51); GWX 5–2149 (31
classes, 7.8 rounds/s, up to 90, the GWX Fletcher's seven 20 mm). Before the props fix the
same, plus the OAE and GWX props firing (2 rounds in 120 s per range finder).

To measure: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.
