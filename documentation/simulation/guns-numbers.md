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
flooding and men down at 3, 5 and 10 min. Its bounds (*guesses* until measured with the
current rules, together with `SHELL_WATERLINE_BAND`):
- stock (armour 100; the 4.7-inch's `AP` 25, a quarter through): first hit within 6 min,
  integrity at least 0.75 at 10 min, afloat, no compartment destroyed, level (flooding under
  0.2).
- packs (armour 40): first hit within 2 min; not lost before 210 s (OAE) or 300 s (GWX); the
  hull damaged by 10 min; men down within 5 min on at least one seed; OAE also a leak within
  5 min and integrity at most 0.7 at 5 min. OAE's 20 mm (`AP` 11, 0.275 through) wears the
  hull; GWX's 20 mm and most of its 5-inch rounds stay below the armour.
- `real_shelling_dive_after_hits` (dive to 40 m at Standard 90 s in): at most one stock seed
  lost; the packs' losses are printed, not checked (`open-values/weapons.md`, OAE shelling
  losses).

Synthetic (`guns::tests::ai_rounds_fly_as_shells_and_strike_the_hull_they_meet`, the stand-in
ship gun bow-on at 900 m from a stopped surfaced boat, 90 s): an elite crew strikes her with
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

To measure: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.
