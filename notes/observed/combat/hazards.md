# Mines, harbour nets and survivors: the owner's account

Source: the owner, 2026-12-13 (from play of the original; no screenshots, no figures).

## Survivors

- In **OAE and GWX**, a sinking ship **puts out lifeboats and men in the water**; they
  **drift for a while**.
- They are **atmosphere only**: the boat cannot pick anyone up.
- In **stock there are none**: a ship goes down with its fire, smoke and the usual debris,
  and nobody leaves it (corrected by the owner, 2026-12-13). Both packs build in a
  lifeboats-and-debris addition: a lifeboat-and-debris library and lifeboat crew figures
  (two crew files in GWX, one in OAE) and a lifeboat sound; stock's data has none of these.

Comparison: stock ships no lifeboat or survivor model (`data/Library` has none); OAE and GWX
ship a lifeboat-and-debris library (two rafts, two men in the water, crates, barrels) and
lifeboat crew figures (`notes/content/units/library.md`, our note). The owner does not give
how many boats and men there are, how long they drift or how fast. The packs' data gives the
boats' number per ship and their drift (`notes/content/units/library.md`, "Hazard models"); the
lifeboat sound is a 30 m loop.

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
150–200, 10 / 40 m: as the owner says). `MineFieldDummy.dat` carries `StaticObject`
`SquareLength=20` in all three sets (`AntiSubNetDummy.dat` 200). `NavalMine.dat` and the
net's `SteelNet` node carry `VisibleUnderWater` `Under=true`; the mine is also an
`UnderWaterFloatingObject`. The missions' and campaign layers' `[OrdnanceUnit N]` of
class `Minefield` (`notes/formats/mis/README.md`) lie on approaches and channels (our note, from
their positions). The ordnance class files (`Minefield.cfg`, `.eqp`) hold only the class
name and type.

### A mine hit in the packs (the owner, 2026-12-13)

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

### How a charge or mine damages and floods a boat (the owner, 2026-12-13)

- **Spread**: a depth charge (and so a mine) damages every compartment within its outer
  radius; each compartment's share depends on the distance from the blast to that
  compartment's nearest part. Full damage only inside the small core (`MinRadius`: stock
  4.5 m, OAE 6–8 m), tapering steadily out to `MaxRadius` (stock 40 m, OAE 40–50 m); full
  figures stock 170–230, OAE 85–260 or 95–320 by charge. A Type VIIC's compartments are
  about 8–10 m long, so a close charge abeam hits one or two hard, the neighbours
  noticeably, the far ends lightly. Holes then depend on each compartment's `HitPoints`
  (stock mostly 200, the packs 400–450, batteries and fuel lower). GWX's ship charge, read
  from its data (2026-12-13): 170–230, 4.5 / 40 m, as stock.
- **Flooding does not get faster with depth**: the inflow depends only on the hole's size
  and the compartment's `FloodingTime`.
- **What does get worse with depth**: below the crush depth the hull takes damage itself,
  and that depth shrinks with the hull's integrity (about 240 m for a whole stock VIIC, from
  its `MaxDepth`; the owner, 2026-12-13: keep it). The boat cfg's `CrashDepth` (stock 70 m,
  packs 80 m) is only the target depth of the crash-dive order: nothing happens to the hull
  there, and a stock VIIC lives below it for hours. The `Crash Depth` keys in `Zones.cfg`
  belong to surface ships' flooding zones and do not apply to the boat's compartments (the
  owner, 2026-12-13, correcting an earlier mix-up). Submerged, every depth-charge hit can open a hole (all counts as at the waterline), on the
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

## Harbour nets

- **Anti-submarine nets block harbour entrances at depth.**
- **Running into one stops the boat and damages it.**
- The way past is to **find the gap or go over it on the surface**.

Comparison: the `AntiSubNet` ordnance units are lines of net panels from the entity's
position through its waypoints (`notes/formats/mis/README.md`); the net model hangs about 37 m from
its top (`AntiSubNet.dat`, our measurement of the model's bounds). No damage record or rule
for the net is in any set (searched 2026-12-13: no `.zon`, `.sim` or cfg entry; the
`.dsd` links only the two collision sounds).
