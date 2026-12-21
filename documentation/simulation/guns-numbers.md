# Guns: numbers (tests, real data, rates of fire)

Part of [guns.md](guns.md): the figures the gun tests print and what to measure.

The shelling and gunfire figures below are to be measured again with the current rules:
ships' hit points from their hull records, every gun round acting on a ship's flotation zones
and the boat's rooms by its own record, the AI's flown rounds, and no cap on the boat's shell
wear. The escort rates of fire are measured with the current crew table.

Numbers. Synthetic (`tests/it/guns.rs`): stand-in 8.8 cm against a stopped 78 m merchant
(2300 t) broadside at 1.5 km: 52–71 rounds, nearly all hits, sunk after 3.5–5 min; a 4-inch
on a stand-in escort against a stopped surfaced boat at 1.5 km, 5 min, 10 seeds: 69 hits in
294 rounds (at 3 km the laying on the tower gives about 1 hit in 270).
Real data (`real_combat`): stock Type VIIC 8.8 cm (750 m/s, 2 km in 2.9 s, a round every
4 s; stocked from `Basic.cfg` with 40 AP / 160 HE / 40 star, the gun's own magazine has
AP 120 / AA 40 / star 5 and no HE) against the stock C2 freighter (`KLS`, 140 m, 6200 t)
stopped broadside: at 1.5 km 130–139 rounds, 123–129 hits, sunk after 9 min; at 3 km
178–200 rounds, 123–135 hits, sunk after 12–23 min. Historical: a 8.8 cm gun action
against a lone merchant of 2000–6000 GRT took some 30–150 rounds and often an hour or
more, and was sometimes finished with a torpedo. The 1942 Type VIIC fit loads in all three
sets (8.8 cm plus two 2 cm). Stock missions: 278 of 344 units carry guns, OAE 107 / 137,
GWX 2472 / 2959.

Shelling of the boat (`tests/it/shelling.rs`, synthetic 4-inch on a C2-sized merchant at
900 m, 10 min, 4 seeds, default veteran crew): afloat at 6 min; a boat afloat at 10 min is
level with no compartment destroyed (one seed of four may be lost between 6 and 10 min,
which is judged right against a veteran crew). Real data
(`real_shelling_slow_ten_minutes_at_900_m`, seeds 1–4, the slice's VIIC and C2, stopped broadside
at 900 m, the boat surfaced and stopped; the C2 sees the boat, is alerted about 15 s in and
makes 7 kt 60 s later; a stock C2 has no gun in its `.eqp`, so the stock Liberty's 4.7-inch
stands in (one deck gun); each boat with its set's compartment hit points, hull armour and
hull points). It prints the first hit, leak, flooding and casualty, and the integrity,
flooding and men down at 3, 5 and 10 min, and per mount its rounds and hits (the hits by
`ShellHit::mount`, as they land). `SHELL_WATERLINE_BAND` 0.45 m is fitted here (*our fit*:
0.3–0.8 tried; above about 0.5 OAE's merchant guns sink the boat within three minutes on half
the seeds, at 0.3 OAE's boat is not badly hurt within five minutes on every seed; the stock
hits barely depend on it). Measured: stock 1–4 hits in 92–97 rounds, the first at 55–220 s,
0–7 % of the hull lost at 10 min (lighter than the observed 7–17 %); OAE 45–95 hits, the
boat lost at about 390 s on one seed of four and 0.0–0.26 integrity at 10 min on the rest;
GWX 45–93 hits (mostly 20 mm), 0.71–0.90 integrity at 10 min, men down on one seed at about
7 min. Its bounds (*our fit*):
- stock (armour 100; the 4.7-inch's `AP` 25, a quarter through): first hit within 6 min,
  integrity at least 0.75 at 10 min, afloat, no compartment destroyed, level (flooding under
  0.2).
- packs (armour 40): first hit within 2 min; not lost before 210 s (OAE) or 300 s (GWX); the
  hull damaged by 10 min; OAE also men down within 5 min on at least one seed, a leak within
  5 min and integrity at most 0.7 at 5 min (GWX's men fall late or not at all: lighter than
  the ceiling). OAE's 20 mm (`AP` 11, 0.275 through) wears the
  hull; GWX's 20 mm and most of its 5-inch rounds stay below the armour.
- `real_shelling_dive_after_hits` (dive to 40 m at Standard 90 s in): at most one stock seed
  lost; the packs' losses are printed, not checked (`open-values/weapons.md`, OAE shelling
  losses).

Synthetic (`guns::tests::ai_rounds_fly_as_shells_and_strike_the_hull_they_meet`, the stand-in
ship gun bow-on at 900 m from a stopped surfaced boat, 90 s): an elite crew strikes her with
every round (11 of 11), a green one with none of 7.

Escort rates of fire (`real_gunfire_slow_escort_rates`: every escort class, cfg `UnitType` 3–4,
its 1942-06 fit, held stopped broadside 900 m from the stopped, surfaced boat (an escort
that sees a surfaced boat closes on her, and her turns would take mounts out of their arcs),
120 s; every
mount stays within its data's ceiling, fires at least the full loads the slowest (green)
crew would fire between its first and last round, and props fire nothing).
`real_gunfire_open_fire_distances` checks each set's `Sim.cfg` triples and that a
destroyer's light flak fires 300 m inside `[AI AA guns] Max fire range` and not 400 m beyond
it while the main guns fire at both (stock also at 1.5 km: main guns only).

With the crew table (default veteran crews, pause up to 0.4 of `Max fire
wait`): per mount stock 4.7-inch singles 11–12 rounds a minute, 4-inch twins 16–17; OAE
4-inch twins 22–25, 4.7-inch twins 16–17, 5-inch singles 5–6; 20 mm stock 141–219, OAE
168–379, GWX 146–243; 2-pdr quadruples 186–227; 40 mm twins 107–128. Whole ships: stock
202–704 rounds a minute (8.4 rounds/s, up to 28 in one second); OAE 36–1170 (9.9, up to
41); GWX 15–1068 (9.2, up to 41). `real_gunfire_open_fire_distances` with the boat stopped: stock and
OAE escorts see her and fire as at 6 kn (fewer rounds); the GWX destroyer does not see a
stopped boat at 3.2 or 3.9 km and fires nothing (ships fire only at what their lookouts
hold).

The lay on a surfaced boat (`real_gunfire_destroyer_lays_on_a_surfaced_boat`, in
`tests/it/real_gunfire_lay.rs`: each set's first destroyer with a surface gun, held stopped
broadside 2 km from the stopped, surfaced VIIC, three seeds on each side, 150 s): every
surface round leaves within 8° of its barrels (measured under 1°); the median crossing at
most 2.5 m over the casing; at most 60 % of the rounds over; at least 1 % hits. Measured:
stock DDCClass 616 rounds, 3.6 % hits, median 1.2 m, 53 % over; OAE DDBourrasque 532,
2.6 %, 2.8 m, 55 %; GWX DDA&B 670, 3.0 %, 1.7 m, 54 %. The same lay at 1 km gives the
destroyers' main guns 5–11 % hits and at 4 km 1–2 %; the armed trawler's bow gun 9 % at
1 km.

The lay over the bow (`real_gunfire_trawler_lays_flat_over_the_bow`: the armed trawler,
`PCTrawler`, stock and GWX, stopped 600 m and 1.5 km from the boat dead ahead, 4° and 20°
either side, 60 s): she fires on every bearing but 4° to starboard, where the bow gun's
data window closes fire below 18° (held there, never laid high), no gun is laid above 10°
and every round leaves within 8° of its barrels. Measured: stock 10 rounds (the bow gun
alone) at 1.5 km, laid at 0.9°, 180–410 rounds at 600 m (with the 20 mm; 370 at 4°, the
20 mm alone), 11–36 hits; GWX 180 rounds on each open bearing, laid at most 0.4°, 5–20
hits, nothing at 4°; every round within 1.2° of its barrels.

To measure: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.
