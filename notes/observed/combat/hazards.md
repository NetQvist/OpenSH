# Mines, harbour nets and survivors: the observer's account

| | |
|-|-|
| **Status** | Likely (an account, no figures) |
| **Provenance** | user observation (2026-12-13): the observer's account from play of the original (no screenshots, no figures); stock, OAE and GWX as named per item. |

## Survivors

- In **OAE and GWX**, a sinking ship **puts out lifeboats and men in the water**; they
  **drift for a while**.
- They are **atmosphere only**: the boat cannot pick anyone up.
- In **stock there are none**: a ship goes down with its fire, smoke and the usual debris,
  and nobody leaves it (corrected by the observer, 2026-12-13). Both packs build in a
  lifeboats-and-debris addition: a lifeboat-and-debris library and lifeboat crew figures
  (two crew files in GWX, one in OAE) and a lifeboat sound; stock's data has none of these.

Comparison: stock ships no lifeboat or survivor model (`data/Library` has none); OAE and GWX
ship a lifeboat-and-debris library (two rafts, two men in the water, crates, barrels) and
lifeboat crew figures (`notes/content/units/library.md`, our note). The observer does not give
how many boats and men there are, how long they drift or how fast. The packs' data gives the
boats' number per ship and their drift (`notes/content/units/library.md`, "Hazard models"); the
lifeboat sound is a 30 m loop.

Mod-pack documentation (clean-room rewrite, `oae/oae-edition-manual`), read 2026-12-14: the
player cannot help survivors in boats and rafts, as the observer says. No approved document of
either pack describes ships picking survivors up, how many there are or how long they stay;
OAE's sound update lists new lifeboat sounds (`oae/sound-update`), and GWX's credits
list an updated lifeboats-and-debris addition (`gwx/kc-dev-team-and-credits`).

## Mines

- **Minefields guard harbour approaches and some channels.**
- **Touching a mine does heavy damage and often sinks the boat**: it is usually fatal or
  close to it.
- **No detection**: the crew never reports a mine, the hydrophone does not hear one, and
  mines are not on the map. In clear water the only sign is a glimpse through the periscope
  or from the bridge: the mine model is drawn under water (its `VisibleUnderWater` flag).
- **No influence mines in any set**: all are moored contact mines that fire only when the
  hull touches them.
- **Placement**: missions place minefields as squares that fill with mines (the minefield
  object `MineFieldDummy`, `SquareLength=20`).
- **Damage** comes from the mine's own weapon record: stock damage 200–320, full-damage
  radius 2 m, outer radius 40 m; OAE 150–200, 10 m, 40 m; applied with the explosion
  model's radius falloff as for other explosions.
- **Ways through**: depth, slow speed, and staying in swept channels behind own ships.

Comparison (2026-12-13, read from the data): the mine's record is the `Explossive`
controller of `NavalMine.zon` (`AmmoDamageInfo` stock and GWX 200–320, 2 / 40 m; OAE
150–200, 10 / 40 m: as the observer says). `MineFieldDummy.dat` carries `StaticObject`
`SquareLength=20` in all three sets (`AntiSubNetDummy.dat` 200). `NavalMine.dat` and the
net's `SteelNet` node carry `VisibleUnderWater` `Under=true`; the mine is also an
`UnderWaterFloatingObject`. The missions' and campaign layers' `[OrdnanceUnit N]` of
class `Minefield` (`notes/formats/mis/README.md`) lie on approaches and channels (our note, from
their positions). The ordnance class files (`Minefield.cfg`, `.eqp`) hold only the class
name and type.

### Crossing a wide field (the observer, 2026-12-14)

- **Statement**: in the original, an OAE Type VIIC leaving Brest surfaced crossed the Allied
  fields about 100 km west (`Minefield#23`, `#26`) almost every time without a hit.
- **Their reading, marked by them as their reading and untested**: `Density` is mines per
  km² (spacing about 1/√density km); each mine sits at a random depth in the
  `HeightInterval` band; the waypoint `Radius` is half the field's width in km (a 10 km
  band for `Radius` 5); along the line the circles touch and do not overlap (no doubled
  density); the swept width is about the boat's beam plus the mine (about 7 m), not a wide
  trigger radius; a mine counts only if its depth lies within the hull (a surfaced VIIC draws
  about 5 m, so only the top of the 4–15 m band reaches it).
- **Their expected figures**: about 0.05 mines a surfaced crossing of `#23`, 0.08 of `#26`,
  about 1 in 8 with both (1943–44); about 1–1.5 at periscope depth; none at about 30 m (under
  them all); the small `Radius` 1 fields at 1–3 m well under 0.1 a pass.

Comparison (2026-12-14, OpenSH against the statement): before, `Density` was read as the
percent of 20 m squares holding a mine (10 → 250 mines a km², 25× the reading above) and
`Radius` as the whole width (5 km), and a mine counted within its body radius of the hull box
in depth as well (its centre down to 1.91 m below the keel): about three mines a surfaced
crossing, and the soak lost boats there. Now read as the observer reads it, with the data's
sizes: beam 5.3 m (OAE VIIC cfg) and the mine body 3.82 m across (`NavalMine.dat`, measured),
so 9.1 m swept, not the observer's 7 m; the depth test is the hull's keel to tower top (surfaced
VIIC keel 4.58 m from its model). Test `real_hazards_brest_field_crossings` (OAE, mean over
1500 surfaced / 300 periscope / 200 deep crossings at different places and seeds): surfaced
`#23` 0.049, `#26` 0.066 (both about 1 in 9); periscope depth (keel 12 m, the hull from 1.3 to
12 m) 0.69 / 0.94, below the observer's 1–1.5 since the hull's top 3 m are above the band;
keel at 30 m none; `Minefield#36` (1 km, 5 a km², 1–3 m) surfaced 0.091, just under 0.1 (the
data's 9.1 m swath).

### A mine hit in the packs (the observer, 2026-12-13)

- **A mine hit is a depth charge going off at point-blank range.** The records compare:
  stock mine 200–320 full within 2 m against the depth charge's 170–230 full within 4.5 m;
  GWX mine and depth charge as stock's; OAE mine 150–200 full within 10 m against its depth
  charges' 85–260 full within 6–8 m.
- **GWX, submerged**: a mine usually finishes the boat, either lost on the spot or left
  flooding at depth with its equipment failing; surviving is the exception.
- **OAE, submerged**: the boat is usually crippled: compartments flooding, equipment
  wrecked, a long fight to stay afloat. It is often survivable if the boat surfaces and the
  repair teams get to work; a second mine, or any second hit before the repairs, is usually
  the end.
- **Surfaced**: the same blast against the outer hull, but without the sea's pressure, so
  in both packs a boat is more likely to survive a mine on the surface than submerged.

### How a charge or mine damages and floods a boat (the observer, 2026-12-13)

- **Spread**: a depth charge (and so a mine) damages every compartment within its outer
  radius; each compartment's share depends on the distance from the blast to that
  compartment's nearest part. Full damage only inside the small core (`MinRadius`: stock
  4.5 m, OAE 6–8 m), tapering steadily out to `MaxRadius` (stock 40 m, OAE 40–50 m); full
  figures stock 170–230, OAE 85–260 or 95–320 by charge. A Type VIIC's compartments are
  about 8–10 m long, so a close charge abeam hits one or two hard, the neighbours
  noticeably, the far ends lightly. Holes then depend on each compartment's `HitPoints`
  (stock mostly 200, the packs 400–450, batteries and fuel lower). GWX's ship charge, read
  from its data (2026-12-13): 170–230, 4.5 / 40 m, as stock.
  *What OpenSH takes since round 4 (r4weap)*: for the boat's hull the analysis team's rule
  wins (twoteam/behaviour_spec_two_team.md 6.5 (A), twoteam/diving_spec_two_team.md 8.2 (A);
  precedence in `instructions/sources.md`): the fall-off is whole within `MinRadius`, about
  two fifths at 11 m and a sixteenth at `MaxRadius`, and a blow under the hull's armour bar
  ((`ArmorLevel` − `AP` × U(0.8–1.2)) × 4: stock 100) does nothing. This account's "tapering
  steadily out to `MaxRadius`" and the earlier fit (linear to 11 m) are kept here as
  observed. The bar keeps the observer's outcomes for stock: nothing past about 8–10 m, a
  dozen at 20 m untouched, three at 8 m fatal; two at 8 m now leave 9 % of the hull, where
  the observer's boat survived (open question in the questions file, r4weap).
  *Since round 5 (r5weap)*: the curve between the radii is the analysis team's 1 / s², s
  from 1 at `MinRadius` to 4 at `MaxRadius` (twoteam/behaviour_spec_two_team.md 6.5 (A)),
  0.60 at 8 m for the stock charge, and the compartments take the same curve and the same
  bar (6.5 (A), "The bar for zones"); the earlier linear fit for the compartments is
  replaced. Two stock charges at 8 m then break about a quarter of hulls outright and leave
  the rest at 0–0.19 of the hull (twoteam/diving_spec_two_team.md 8.2 (A), round 5): the
  observer's survival of two at 8 m still disagrees for stock (it fits OAE's VIIC and
  charges); the analysis team asks which set it was and how the 8 m was judged (to the
  hull's surface or her centre line). Still open (questions file, r5weap).
- **Flooding does not get faster with depth**: the inflow depends only on the hole's size
  and the compartment's `FloodingTime`.
- **What does get worse with depth**: below the crush depth the hull takes damage itself,
  and that depth shrinks with the hull's integrity (about 240 m for a whole stock VIIC, from
  its `MaxDepth`; the observer, 2026-12-13: keep it). The boat cfg's `CrashDepth` (stock 70 m,
  packs 80 m) is only the target depth of the crash-dive order: nothing happens to the hull
  there, and a stock VIIC lives below it for hours. The `Crash Depth` keys in `Zones.cfg`
  belong to surface ships' flooding zones and do not apply to the boat's compartments (the
  observer, 2026-12-13, correcting an earlier mix-up). Submerged, every depth-charge hit can open a hole (all counts as at the waterline), on the
  surface only waterline hits; the pumps have a depth limit, so a flooded boat must come
  shallower to recover.

GWX against OAE in the data (read 2026-12-13, before any tuning): the boat's eight
compartment sections of `Zones.cfg` are the same in both packs (`HitPoints` 400–450,
`Flotability` 20–35, `Critic Flotation` 0.01–0.03, `FloodingTime` 80–140, `Armor Level` -1),
as are `[Global Params]` `Armor Level Factor` 4 and `Penetration Threshold` 0.2; the boat's
`.zon` hull is the same (`ArmorLevel` 10, `Hit_Points` 500; `CrashDepth` 350 / 371 m); the
damage and repair sides of `Basic.cfg` and the realism presets' vulnerability and repair
switches are the same. What differs: the mine's record (GWX 200–320 full within 2 m, OAE
150–200 full within 10 m: at point-blank GWX's mine is about 1.5 × OAE's), the boat cfg's
`MaxDepth` (GWX 300 m, OAE 280 m: GWX's crush depth is the deeper) the crew sizes
(`NrMinSeamen` Type VII 20 against 18) and the fatigue rates (`[FATIGUE_COEF]`, which bear on
a tired team only over hours). Nothing else in the data makes a GWX boat weaker
against a mine than an OAE boat.

Comparison (2026-12-13, OpenSH against the account above; `documentation/simulation/hazards.md`,
"Hazards" tests): a point-blank depth charge and a point-blank mine do the same kind of
damage in our model, so the gap was not in the mines. With the old guessed leaks (0.05 m³/s
per 1000 charge units, sealed by the crew) every set's boat that surfaced after one mine or
charge stayed afloat with little water, and pack boats were left at about 0.65. With the
zones' flooding rule (holes past `Critic Flotation` fill at the holed share of `FloodingTime`)
a boat that holds its depth after a point-blank hit is lost in every set; one that surfaces
and mans damage control survives one OAE or GWX mine and is lost to two GWX mines, while two
OAE mines leave it afloat (0.22–0.35). Rerun with the damage-control team manned before the
blast in every case (`documentation/simulation/README.md`, "Point-blank survey"): hit on the
surface, OAE survives one or two, GWX is lost to one mine or charge and stock to a mine; the
surfaced team is 3 men in GWX and 4 in stock against 8 in OAE and 8 dived. Open: GWX's
single mine is still survivable when the boat is hit dived and surfaces, an OAE second hit
does not usually end it, and a boat hit on the surface does not yet fare better than one hit
dived.

### One close charge on a dived boat (the observer, 2026-12-13)

- **Data (stock)**: the ship charge `AmmoDamageInfo` of `DepthCharges.zon`: `MinEF` 170,
  `MaxEF` 230, `MinRadius` 4.5 m, `MaxRadius` 40 m. The boat's compartments in `Zones.cfg`
  (command room, both quarters, both torpedo rooms, diesel and electric engine rooms):
  `HitPoints` 200, `Armor Level` -1, `FloodingTime` 120; `Critic Flotation` 0.1 for the
  torpedo rooms, 0.15 the engine rooms, 0.2 the quarters, 0.25 the command room.
- **One charge at 4–5 m, about 60 m deep, does not sink her.** The nearest compartment is
  badly holed (about 170–230 of its 200 points, often a full hole) and floods at nearly the
  full rate (it would fill in about 2 min unchecked). The neighbours, 8–15 m from the blast,
  take a smaller real share, usually enough to pass their low thresholds, so one or two
  leak slowly at a fraction of the rate. The far end takes light damage, usually below its
  threshold: dry. The damage-control team goes to the worst hole first and with a
  reasonable crew usually stops the main leak before the compartment is full: one
  part-flooded compartment.
- **Acting at once** (blow, flank, planes up) a Type VIIC with one compartment part-flooded
  rises steadily and surfaces heavy, down by the damaged end. **Waiting a couple of
  minutes** she gets heavy enough that blowing alone does not lift her; she needs speed and
  planes, and may keep sinking slowly at 60 m until the team catches up.
- **Lost for good only with two compartments fully flooded.** One charge at 4–5 m rarely
  does that; it takes a second close charge, or one landing between two compartments.
- **Diagnosis**: a boat that cannot surface even with an immediate blow floods too heavily
  (check the neighbours' share and the flooding speed); one that surfaces almost dry floods
  too lightly.

Comparison (2026-12-13, OpenSH against the account above; `documentation/simulation/damage.md`,
"Shock spread", "Boat compartments", "Crush depth"): before, one stock charge at 4.5 m abeam
the bulkhead between the aft quarters and the command room holed both by about half, the two
flooded about a third of the reserve within a minute, the boat ordered up at standard could
not climb (the HP blow at 60–78 m runs at about 0.2 of its surface rate), and the hull left at
about a fifth lowered the crush depth to about 40 m, where the wear fed back on the crush depth
until the hull broke about 180 s after the hit. Our reading, now modelled: each compartment's
share is taken at the middle of its length (the neighbours of the hit compartment then lie
8–10 m from the blast, as the observer says; the earlier "nearest part" would put them at 5–7 m
and flood them nearly as hard as the hit one), the nearest takes about 0.85 of the charge's
effect against its hit points, the boat's floodable compartments together hold four times
her reserve buoyancy (two average compartments full lose her), and the crush depth never comes
shallower than a quarter of `MaxDepth` (the observer's "sinking slowly at 60 m until the team
catches up" with a hull left at about a fifth). Test `damage_control.rs`
`one_close_charge_answered_at_once_surfaces_heavy`: a charge 4.5 m abeam the diesel room,
blow and flank at once, surfaces after 112 s from 60 m (never deeper than 60.6 m), the diesel
room 37 % flooded, the electric room leaking slowly (2 %), the boat 0.19 of her reserve heavy.

Specification used (2026-12-18, round 7): twoteam/behaviour_spec_two_team.md 6.5 (A) "The
distance for a zone" takes each compartment's distance to the nearest point of its own box,
not the middle of its length. OpenSH now follows it (confA2): a stock charge 4.5 m abeam the
middle of a compartment reaches the neighbours' boxes at about 6 m and holes them 0.55-0.75
instead of the observed light leaks, and one such charge loses a boat at 30 m within ten
minutes in the test (`depth_charges_by_distance`; three rooms holed). This disagrees with the
account above (one close charge does not sink her, the neighbours take a smaller share); the
account stays as recorded and the disagreement is on the analysis team's question list
(confA2).

Specification used (2026-12-19, round 9): twoteam/answers_round9_weapons.md confB B 6.5 (A;
A? reconciliation) settles that each room takes its share against its whole `HitPoints`, holed
as much, the boxes not shortened: a stock charge 4.5 m abeam a room does 170–230 to it (0.85
to whole) and 134–182 to each neighbour, three rooms leaking. OpenSH drops the fitted 0.85 share
(`SHOCK_ZONE_SHARE`) for the whole share: the mean charge at 4.5 m now makes the room whole, and
the test `one_close_charge_answered_at_once_surfaces_heavy` moves the charge to 5.5 m (0.85 of
the room), where the boat at 30 m surfaces after about 7 minutes with three rooms leaking. The
item also reads the rooms' `Armor Level` -1 as no bar; OpenSH keeps the hull's bar for the
rooms under a charge (6.5's round-5 rule), because without it a dozen charges at 20 m (each
about 0.19 of a room) wreck every room, against the account above that they leave the boat
untouched. Both disagreements are on the analysis team's question list (r9weap).

### A close charge's jolt (the observer, 2026-12-12)

- When a charge goes off close to the dived boat she **lurches**, then gets **a couple of
  smaller kicks a moment later**.

Specification used (2026-12-18): twoteam/behaviour_spec_two_team.md 2.17 (A) gives the push
as the charge's `explosion_impulse` × (1 − distance ÷ `explosion_range`) at the hull's
nearest point, then a push 1.5 times as large the other way 0.3–0.5 s later and another 1.5
times back 0.6–0.8 s after the blast. OpenSH now follows the item (`asw::jolt_boats`,
`JOLT_AFTER`); the observed "smaller" later kicks disagree with its larger ones and are on the
analysis team's question list (confA2).

Specification used (2026-12-19, round 9): twoteam/answers_round9_weapons.md confA2 B 2.17 (A)
makes the 1.5 the size of the push itself and the first push's speed change the impulse ÷ the
hull's mass in long tons; OpenSH now takes the heave from that (stock 1000 at a dived VIIC's
hull: about 1.15 m/s, against the earlier guessed 0.6 m/s). The item leaves the observed
"smaller" kicks unreconciled (A?); the observation stays as recorded.

## Harbour nets

- **Anti-submarine nets block harbour entrances at depth.**
- **Running into one stops the boat and damages it.**
- The way past is to **find the gap or go over it on the surface**.

Comparison: the `AntiSubNet` ordnance units are lines of net panels from the entity's
position through its waypoints (`notes/formats/mis/README.md`); the net model hangs about 37 m from
its top (`AntiSubNet.dat`, our measurement of the model's bounds). No damage record or rule
for the net is in any set (searched 2026-12-13: no `.zon`, `.sim` or cfg entry; the
`.dsd` links only the two collision sounds).

## Specification used (2026-12-17)

The crush rule now follows twoteam/diving_spec_two_team.md 8.2, 8.3 (A): the effective crush
depth is 10 m plus the rest of the hull's `.zon` `CrashDepth` (stock VIIC 346 m) times the
hull's remaining strength, the wear starting at seven tenths of it and growing in a straight
line to the `.zon`'s `CrashSpeed`. A healthy stock VIIC now starts to wear at about 244 m
keel (observed about 240 m, agreeing); held at 300 m a stock VIIC (`CrashSpeed` 2 over 250
hit points) was lost in about 1 min (observed 3½–4 min), at 350 m in about 40 s (observed
about 2 min), and a hull at half strength fails at about half the depth
(observed onset about 125 m at half hull). The analysis team's round-3 answer
(twoteam/diving_spec_two_team.md 8.3 (A?)) keeps the observation: both observed times fit
the rule with the loss at about 0.27 of `CrashSpeed` (no source for the factor found). With
it a stock VIIC held at 300 m keel is lost in about 218 s and at 350 m in about 146 s
(fixround, 2026-12-17, from the rule; not yet measured in a real-data run).

The conformance review of 2026-12-18 withdrew that factor (twoteam/diving_spec_two_team.md
8.3 (A), corrected: the wear reaches the full `CrashSpeed` share at the crush depth, no
factor). From 2026-12-18 (confB) OpenSH follows it: a healthy stock VIIC held at 300 m keel
is lost in about 59 s, at 350 m in about 39 s (from the rule; the spec's 57 s and 39 s);
the stand-in class of the pressure tests (crush depth 300 m) in about 41 s and 30 s. The
observed 3½–4 min and about 2 min above stay recorded; the disagreement is with the
analysis team.

The mine depth band now follows twoteam/behaviour_spec_two_team.md 11.2 (A): centred on
`HeightIntervalMin`, OAE's `#23` and `#26` lie 10–20 m down. Measured (finaltest,
2026-12-18, `real_hazards_brest_field_crossings`, same crossings as above): surfaced none in
either field, periscope depth 0.32 / 0.40, keel at 30 m 0.15 / 0.14, `#36` surfaced 0.091.
The observed figures above (0.05 / 0.08 surfaced, 1–1.5 at periscope depth, none at 30 m)
stay recorded; the specification wins and the disagreement is with the analysis team.
