# Damage zone rules: Zones.cfg

| | |
|-|-|
| **Status** | Confirmed for the file grammar, the zone list, ids, key sets and the cross-links (Zones.cfg <-> `.zon` box types, `Basic.cfg` equipment slots, unit `[2DCompartments]` names); Likely for the meaning of each numeric key |
| **Provenance** | `data/Zones.cfg` of `assets/{stock,oae,gwx}` parsed (stock 195 sections, 192 zone-list entries; every key counted, value ranges and distributions computed); the file's own header comment (documents the structure and the effect key); cross-checked against `notes/formats/zon.md` (box types), `Basic.cfg` slot tables (`boats.md`) and `notes/manual/crew-and-damage.md`. |
| **Files** | `data/Zones.cfg` (one per set). Sections: stock 195, OAE 232, GWX 215. |
| **OpenSH parser** | `opensh-sim::fire::data::ZoneTable` (`[Zones List]`, `HitPoints`, `Multiplier`, `CargoType`, every `Effect<n>=#name, percent` line with its start share (`#Fire_small`/`#Fire_big` start the fire model, any other name raises a `ZoneEffect` event), `Critical` / `Critical Chance`, the global `CargoExplosionRange`, `AmmoExplosion`, `FuelExplosion` (an absent or commented-out line, GWX's fuel one, is no effect), `AmmoForceMultiplyer`, `FuelForceMultiplyer`; used as: a ship zone's fire starts at its first fire line and its size follows the damage past the highest line reached, no dice, growth, spread or burn-out (twoteam/behaviour_spec_two_team.md 6.6, 6.7 (A)); a cargo explosion reaches `CargoExplosionRange` × the force factor and names its effect (6.8 (A))); `damage::keel::KeelTable` (keel category zones); `damage::equipment` (`Flotability`, `HitPoints`, `FloodingTime`, `Critic Flotation`, `Armor Level`, `Destructible`, `Father`, `[Global Params]` armour rule); `air::parts` (the aircraft zones' `HitPoints`, `Multiplier`, `Armor Level` with the same armour rule: the parts aircraft are damaged by, `documentation/simulation/aircraft.md` Damage). Read but not used: `Crash Depth` (the sinking model has no per-zone collapse; ships sink by their flooding and keel rules) and the ship zones' `Flotability` (ships flood by their hull model, not by zone buoyancy). Burnable zones (a fire effect or a cargo type): stock 39 of 190, OAE 44 of 227, GWX 46 of 210; zones tracked by the fire rows also include those with another named effect or `Critical`. Burnable zones (a fire effect or a cargo type): stock 39 of 190, OAE 44 of 227, GWX 46 of 210. Use: `documentation/simulation/fires.md`, "Fires". |

## Grammar
`[Zones List]`: `<index>=<zone name>` for index 0..191 (stock), the list order is the zone **id**
(file comment: the index only provides uniqueness; one must add entries in order). Each name has a
section `[<zone name>]` (case-insensitive) with the properties below. The comment shows the effect
syntax `Effect1=#Fire_small, 0` / `Effect2=#Catastrofic_explosion, 100`: effect name and the **damage
percentage at which it starts**. `[Global Params]` holds the explosion constants. Mismatches in stock:
zone-list names `blabla` (id 65) and `PlanePropeller` (id 92) have no section; sections
`SRRadio`, `SmokeMedium`, `SmokeSmall` (and `Global Params`) have no list entry, so they have no id. Mods append new ids at 192+ (OAE to 230, GWX to 212) and keep ids 0..191 unchanged.

## Keys of a zone section (stock, 193 sections)

| Key | Count | Type / range | Meaning |
|-----|------:|--------------|---------|
| `Multiplier` | 193 | 1 (163), 5 (22), 10 (8) | damage multiplier on hits to this zone; 5 on keels, engine rooms, fuel and ammunition bunkers; 10 on aircraft engines and propellers (Likely) |
| `Flotability` | 193 | 0..100, 125 zones at 0 | share of the unit's buoyancy provided by this zone (keel 30-60, flood zones 20-40, upper hulls 3-25; Likely) |
| `HitPoints` | 193 | 1..300 (100 x44, 200 x34, 50 x18) | damage the zone absorbs before it is destroyed |
| `Destructible` | 193 | Yes (41) / No | whether the zone can be destroyed outright (removed with an effect) |
| `Armor Level` | 193 | -1 (99 zones: none) .. 100 (flood zones) | armour compared with the projectile's penetration; `[Global Params] Armor Level Factor=4`, `Penetration Threshold=0.2` scale it |
| `Critic Flotation` | 193 | 0.3 (171), 0.99 (5 keels), 0.01 (4 upper hulls), 0.05 (3), 0.1-0.25 (boat compartments) | fraction of the zone's flotation at which it counts as lost; Likely |
| `Critical` / `Critical Chance` | 193 / 27 | Yes (28) / No; 0.05 (26), 1.0 (1) | whether loss of the zone can sink the unit and the probability per event (keels, engine rooms, fuel bunkers, ammo bunkers: 0.05) |
| `FloodingTime` | 193 | 6..120 s (60 x144, 120 x20, 80 x8) | time for the zone to flood once breached |
| `CargoType` | 193 | None (162), Ammo (18), Fuel (9), Custom (4) | explosive or variable cargo; `Custom` = decided per unit (the `CargoInt` of the mission file, `overview.md`) |
| `Crash Depth` | 52 | 0.01..300 m | depth at which the zone is crushed or the sinking ship's zone collapses (merchants 28, small merchants 12, escorts 32, engine rooms 300; planes 0.01..1) |
| `Category` | 48 | text | name of the **2D damage-screen compartment** the zone belongs to (below) |
| `Father` | 62 | zone id | parent zone: all submarine equipment zones point to a compartment zone (below) |
| `Effect1`, `Effect2` | 44 / 17 | `#name, percent` | visual effects started at that damage percent |
| `Exploding Time` | 13 | 0 | delay before cargo explosion (all 0) |

`[Global Params]` (stock): `CargoExplosionRange=25.0` (comment: the range of cargo explosion),
`AmmoExplosion=#Splinter_explosion`, `AmmoForceMultiplyer=4.0`, `FuelExplosion=#oil_explosion`,
`FuelForceMultiplyer=0.5`, `Penetration Threshold=0.2`, `Armor Level Factor=4`. Likely: a zone holding ammo
explodes four times as hard as its hit points suggest, fuel half as hard.

Effects used (all `#`-prefixed names): `plane_on_fire` 30/60/70/75 %, `plane_damaged` 20-40 %,
`dc_bubbles` 10-50 % (boat compartments, leaking after depth-charge damage), `Fire_small` 30-90 %,
`Fire_big` 20 %, `Oil_trace` 20 %, `Splinter_explosion` / `Small_splinter_explosion(_no_halo)` /
`..crewmans..` at 100 %, `sink_bubbles` 1 %. Manual (`notes/manual/crew-and-damage.md`) has three severity levels
(moderate, serious, critical) for compartments; the data only carries effect start percents, no named
severity cut-offs.

## Zone families (ids, stock)

| Ids (approximate, by name) | Family | Notes |
|----------------------------|--------|-------|
| 0-20, 81-88, 103-115 | generic ship zones: keel, rudders, propellers, engine room, fuel/ammo bunkers, cargo, weapons light/heavy, funnels, mast, pipe, flood and flotability helpers, tests | hit points 5-120, multiplier 5 on keel/engine/fuel/ammo |
| 21-37, 42-44, 49-73, 138-149 | submarine compartments and equipment (`U...` names, tubes, planes, batteries, engines, sonar sets) | see below |
| 75-80, 89-102, 151 | aircraft parts: wings front/back, engine, fuel bunker, propeller, rudder, fire/smoke/debris, for fighters (`F_`), medium (`MB_`), light (`LB_`) and heavy (`HB_`) bombers | hit points 1-30, engines/propellers multiplier 10, armor 11 or 1.5, effects plane_damaged / plane_on_fire |
| 116-127, 142-144 | type XXI (`...XXI`) and type II (`...II`) specific copies of flak, pumps, rudder, planes, propellers, decoy | |
| 128-135 | extra stern tubes 2-4 and bow tubes 2-6 | |
| 153-168, 170-177, 181-184 | merchant and escort hull sets: `N...` merchants, `NE...` escorts, `NS...` small merchants, `NT...` | per hull: keel, flotation main/show/upper/empty, engine room, fuel bunker, flood front/back |
| 185-191 | `BB...` battleship set: ammo bunkers, fuel, engine, flotation | hit points 80-150 |
| 136-137, 150, 178-180 | fisher flotation, troops, landing-ship cargo, long antenna, hangar deck, cargo load | |

Per-hull flotation sets: each hull kind uses 7-10 zones so the model sinks by summed flotation loss.
Example stock values: a merchant (`N`) keel 120 hp, flotability 30, critic flotation 0.99, critical 0.05;
main flotation 100 hp, flotability 3, crash depth 28; engine room 100 hp, armor 14, crash depth 300;
an escort (`NE`) keel flotability 45, flotation main 25 (crash depth 32), flood front/back armor 100.

Keel zones per set (Likely, 2026-12-12; `Category=Keel`, read by `damage::keel::KeelTable`):
stock `NKeel` 120 hp × 5 critical chance 0.05 (`NSKeel` 1.0); OAE `NKeel` 200 hp × 1, plus
`TKeel` and `AISKeel`; GWX `NKeel` 351 hp × 1. Measured as hp / multiplier, the stock keel is
about 7 times weaker than OAE's and 15 times weaker than GWX's. With one torpedo taken as
effect 150 at the box (OpenSH's scale), a stock merchant's keel breaks when hit on its keel
boxes (11 of 13 stock classes with keel boxes amidships) and an OAE or GWX C2's does not
(strain 0.38, 0.22). That one torpedo amidships broke a stock C2 in two was observed by an
agent playing the original stock game (2026-12-12, `notes/observed/combat/sinking.md`); the packs'
behaviour is not observed, but matches the observer's input (the observer, 2026-12-12, from play:
in the packs one torpedo amidships rarely breaks a medium merchant; a magnetic shot under
the keel or exploding cargo does). OpenSH reads a keel zone's `HitPoints` as a pool that hits
use up (Likely), so a cargo explosion inside the hull adds to a torpedo's strain: a pack C2
carrying ammunition breaks when the hit hold cooks off (OAE; GWX's keel is too strong).
No under-keel multiplier is in the data (`Zones.cfg` and the torpedo `.sim` carry none; the
`.sim`'s `under_explosion` is an effect link).

### Submarine compartment zones (`Father` targets, ids 24, 25, 29-32, 36, 37, 42-44)

| Id | Zone | HP | Flotab. | Crit. flotation | Flooding s | Effect |
|---:|------|---:|--------:|----------------:|-----------:|--------|
| 24 | Quarters1 | 200 | 30 | 0.2 | 120 | `dc_bubbles` 30 % |
| 25 | Quarters2 | 200 | 10 | 0.2 | 120 | `dc_bubbles` 50 % |
| 29 | DieselEngineRoom | 200 | 20 | 0.15 | 120 | `dc_bubbles` 10 %, `Oil_trace` 20 % |
| 30 | ElectricEngineRoom | 200 | 12 | 0.15 | 120 | `dc_bubbles` 30 % |
| 31 | TowerWatch | 200 | 0 | 0.05 | 60 | armor 15 |
| 32 | CommandRoom | 200 | 30 | 0.25 | 120 | `dc_bubbles` 30 % |
| 36 | TorpedoRoomFront | 200 | 30 | 0.1 | 120 | `dc_bubbles` 30 % |
| 37 | TorpedoRoomStern | 200 | 20 | 0.1 | 120 | `dc_bubbles` 30 % |
| 42 | CommunicationsRoom | 200 | 12 | 0.3 | 120 | `dc_bubbles` 30 % |
| 43 | DeckGun | 200 | 0 | 0.3 | 60 | armor 1 |
| 44 | Flak | 200 | 0 | 0.3 | 60 | armor 1 |

Mod packs (OAE and GWX, the same values in both): the eight pressure-hull compartments
carry 400 hit points (`CommandRoom`, `CommunicationsRoom`, `TorpedoRoomFront`,
`DieselEngineRoom`, `ElectricEngineRoom`) or 450 (`Quarters1`, `Quarters2`,
`TorpedoRoomStern`), `Flotability` 20–35 (quarters 35, stern room 23, electric room 20, the
rest 25), `FloodingTime` 80–140 s, `Critic Flotation` 0.01–0.03 and `Armor Level` -1; the
tower 330 hit points. OpenSH reads hit points, flotability and flooding time of these
sections per set (`opensh-sim::damage::equipment::compartment_zones`).

Per class (read 2026-12-15 from the bytes of each boat class's `.zon`, the zones-controller
boxes placed through the `.dat` node chain, all three sets; Confirmed): the compartment boxes
are the class's own. The Type IIA, IID and XXI have seven, no `TorpedoRoomStern` (37) box,
matching their `[SUBMARINE0]` / `[SUBMARINE3]` `Comp<k>` lists in `Basic.cfg` (no `Comp=8`);
the VIIB, VIIC, IXB, IXC and IXD2 have all eight. Along the hull, stern to bow (stock):

| Class | Compartment boxes, stern to bow (along the model's z axis) |
|---|---|
| IIA, IID | `Quarters2` (25), `ElectricEngineRoom` (30), `DieselEngineRoom` (29), `CommandRoom` (32) with `CommunicationsRoom` (42) inside it, `Quarters1` (24), `TorpedoRoomFront` (36); about 28 m of boxes |
| VIIB, VIIC | 37, 25, 30, 29, 32, 42, 24, 36; about 53 m |
| IXB, IXC, IXD2 | 37, 25, 30, 29, 32, 42, 24, 36; about 60 m |
| XXI | 30, 29, 25, 32, 42, 24, 36 (the stern quarters forward of the diesels); about 61 m |

The packs move some boxes (OAE's VIIB and VIIC put `Quarters2` forward of the diesel room,
OAE's II boxes are 30 m) but keep each class's set. OpenSH places hits and flooding by these
boxes (`opensh-sim::damage::equipment::compartment_spans`).

The zones outside the pressure hull (read 2026-12-15 from the bytes of each boat class's
`.zon`, the same placed boxes, all three sets; Confirmed): only the VIIB, VIIC, IXB, IXC and
IXD2 carry a `DeckGun` (43) box, one each, over the forward deck (model z about −12 to −7 m,
y 1.2–3.3 m: stock VIIC 7.3–12.0 m forward of midships, OAE's 5.5–11.0 m, the IXD2's
4.7–9.9 m); no class has a `Flak` (44) box, and only GWX's XXI a `TowerWatch` (31) box. The
II and XXI have no `DeckGun` box, matching their `[SUBMARINE0]` / `[SUBMARINE3]` lists
without `Comp=9`. The items' `Father` links (`Basic.cfg` `<zone>=<slot>` lines to the
zones; all three sets): the tower's periscopes, aerials, radar warning receiver and the
XXI's snorkel are children of `TowerWatch` (31); the deck gun and the VII's and IX's snorkel
of `DeckGun` (43); the flak guns of `Flak` (44), except the XXI's, whose `FlakGun1` slot is
`FlakGunXXI` (122), a child of `FlakXXI` (116: 200 hit points, `Armor Level` -1, in all three
sets) and whose `FlakGun2` slot maps to `FuelTanksII` (123), a child of the control room (a
slip, like the other types' `FlakGun2` slot on zone 65, which has no section). Our reading:
the three zones are the structure of those places (what the original reports as "Watch
Tower" and "Forward Deck"); OpenSH: `opensh-sim::damage::OUTER_ZONES`,
`equipment::outer_zones`, `outer_spans` (`documentation/simulation/damage.md`, "Tower, deck
casing, flak").

The boat's hull as a whole: the `ColisionableObject` on the root node of the class `.zon`
(read 2026-12-12; Type VIIC): stock `ArmorLevel` 25, `Hit_Points` 250, `CrashDepth` 346;
OAE 10, 500, 350; GWX 10, 500, 371. `[Global Params] Armor Level Factor` is 4 in all three
sets. The observer (2026-12-12): light rounds do nothing to the hull. A first reading held the
round's damage effect against the armour level × the factor (stock VIIC 100, the packs'
40); but no stock round short of the 14- and 15-inch has an effect of 100 (the 8-inch
coastal twin 30–50), and the observer (2026-12-13) reports that stock shore batteries do hurt
the hull (a handful of heavy hits about 0.9, as in the packs). The zone table calls the
armour level "compared with the projectile's penetration", and every `AmmoDamageInfo`
carries one (`AP`, the third value): stock 20 mm 9, 8.8 cm and 3-inch 22, 4-inch and
4.7-inch 25, 5-inch and 6-inch 30, 8-inch 50, 14- and 15-inch 60–65; the packs' 20 mm: OAE
11, GWX 9. OpenSH now holds the round's `AP` against the hull's `ArmorLevel` × the factor
with the equipment's threshold share (2026-12-13, `DamageState::hull_share`): stock 20 mm
0.09 (nothing), 4.7-inch 0.25, 8-inch 0.5; the packs' 20 mm 0.225–0.275, so OAE's 20 mm
wears the hull a little. Comparing `AP` with the level alone was tried: it let the stock
4.7-inch and OAE's 20 mm fully through (both at or over the level) and sank the boat in
three to six minutes in every set. Merchant-gun effects for comparison: stock 4.7-inch AP 12–28 and HE 15–30 (never
100); OAE 5-inch AP 35–400 and HE 80–250, 3-inch AP 10–250, 20 mm AP 5–40; GWX 5-inch AP
20–80 and HE 17–45, 3-inch AP 8–50, 20 mm AP 0.3–7.

Equipment zones (62 with `Father`) are the repairable systems; typical values hit points 40-300,
armor 10-25: periscopes 40 hp armor 25 (children of the tower), antennas 60 hp armor 10, hydrophone 200
hp armor 15, radios 150 hp, radar 200 hp, pumps 300 hp, fuel tanks 200 hp armor -1, diesel and electric
engines 100 hp armor 25, batteries 150 hp (category `Batteries`), torpedo tubes 200 hp armor 20
**destructible**, bow/stern planes 100 hp armor 25, propellers 200 hp armor 25, rudders 150 hp
armor 25 **critical**, deck gun 50 hp destructible, flak guns 100 hp armor 10 or 20, XXI flak 30 hp,
snorkel 60 hp armor 15, decoy launcher 150 hp, sonar sets 100 hp. Parents: tower (31) holds
periscopes, radar/aerial, snorkel (XXI) and warning receiver; command room (32) the pumps and fuel tanks;
communications room (42) the hydrophone, radios, radar, (IX) aft batteries; front torpedo room (36)
bow tubes, bow planes, hydrophone receivers; stern torpedo room (37) stern tubes, rudders,
propellers, decoy; engine rooms (29/30) engines, compressor, creep engines (XXI puts the rudders and
propellers in 30); quarters (24/25) batteries (and the type II stern group in 25); `DeckGun` (43)
the deck gun, snorkel (VII/IX) and external storage; `Flak` (44) the flak guns.

The equipment-zone ids are linked to the equipment-slot indexes of the upgrade tables in
`Basic.cfg` (`<zone id>=<slot index>` lines, `boats.md`), so damaging a zone damages the
matching repairable system; `TimeRecovery` there was read as its repair-time class (Confirmed link, mechanism Likely). OpenSH does not use it for the time: the observer (2026-12-12) gives one pace for every repair (`documentation/simulation/damage-control.md`, "Damage control").

## Cross-links
- `.zon` files: `Boxes[]/Type` = the zone id of this list (`notes/formats/zon.md`, 4104/4104 stock boxes); zone ids
  carry the damage values; the `.zon` additionally holds armour per box.
- `Category` strings equal the compartment names of the 2D damage screen of the unit cfg
  (`[2DCompartments] Name<k>`, `notes/formats/cfg.md`): in the stock units these are `Keel` (49), `Propulsion` (42),
  `Engines Room` (42), `Fuel Bunkers` (42), `Fore Ammo Bunker` (30), `Aft Ammo Bunker` (28); the zone file also
  has `Batteries`, `Command Deck`, `Radio`, `ASW Weapons`, `Heavy/Light Weapons`, `Command Room`,
  `Compressor` (for the boat damage screen and weapons screens of ships).
- Manual (`notes/manual/crew-and-damage.md`): "if any compartment inside the pressure hull is destroyed, the boat
  is lost". Data: the compartments carry `Critic Flotation` 0.05-0.3 and flood in 60-120 s while the
  equipment children are repairable; the loss threshold itself (`Critical=No` for every boat
  compartment, `Critical=Yes` for keels/engine/fuel/ammo of ships) is not explained by the numbers
  (Unknown). Non-repairable hull integrity (manual) has no key here; likely held by the keel/flotation
  zones of the boat.

## Stock vs OAE vs GWX
- Sections 195 / 232 / 215; list entries 192 / 231 / 213. New zones are appended (OAE +38: mine and
  barricade zones, `Floater`, `EngineProtector`, extra merchant/tanker flotation sets, an `Ais...` set of
  nine; GWX +20: same `Ais...` set, `Floater`, trawler sets); OAE removes `FireSmall`.
- Values changed on shared zones: 512 in OAE and 468 in GWX, mostly `HitPoints` (114 / 108), `Armor Level`
  (73 / 75), `FloodingTime` (62 / 62), `Critic Flotation`, `Flotability`, `Crash Depth` (38 each).
  `Crash Depth` appears on 86 / 80 zones (stock 52); a third and fourth `Effect` key appears in OAE.
- `Destructible`/`Critical`/`Armor Level Factor`: same keys.

Boat equipment (slots, repair classes) and the damage page's data: `damage-page.md`.

## Open questions
- Exact damage resolution formula (multiplier, armor, penetration threshold).
- Exact semantics of `Critic Flotation` and `Critical Chance` for sinking.
- Whether `Crash Depth` applies to unit collapse when sinking. It does not set the boat's
  crush depth: the `Crash Depth` keys belong to surface ships' flooding zones and do not
  apply to the boat's compartments (the observer, 2026-12-13; `notes/observed/combat/hazards.md`).
- Role of the sections without list ids (`SRRadio` ...) and of zone names without sections.
