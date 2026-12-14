# Aircraft

## Aircraft

Module `air` (`src/crates/opensh-sim/src/air/`; data notes `notes/content/units/README.md` "Air",
`notes/formats/sim/ai-commanders.md` `cmdr_AIAirplane`; history `notes/manual/enemy-threats.md`).
Aircraft are units (`UnitKind::Aircraft`, `ClassParams::Aircraft(AircraftParams)`,
`ShipCategory::Other`) that `air` moves (not physics); `Body::position.y` is the height. No
hull: damage, collisions, sonar, hydrophones and torpedoes ignore them. `AirState` (in
`state.air`) holds one row per unit, the stores in the air and the scenario's air bases.

| Item | Rule |
|------|------|
| Class data | cfg `MaxSpeed`/`MinSpeed` (knots; unit Unknown), `MaxRadius` (km), `Length`, `Width` (span), `UnitType`; `.sim` `cmdr_AIAirplane` `min_height`, `level_bomber`; `.zon` largest `Hit_Points` *(data: Catalina 50)*; cfg `[Loadout N]` + `.eqp` pylons (`B01`..) = stores per loadout; `.sns` `R01` dated radars. Cruise speed = 0.7 × max *(historical: patrol aircraft cruised at 60–75 % of top speed)*; presented area = 0.3 × length × span *(guess)*. |
| Missions | `.mis` `Type` 300..305 spawn aircraft at the unit's `Height` and `Speed`; waypoints keep their `Height`, `Speed` (knots, 0 = keep) and `Loop` jumps; `DeleteOnLastWaypoint` lands the aircraft at its last waypoint. `Type` 406 units are air bases (`mission::AIR_BASE_TYPE`; reading Likely). The mission `Loadout` (`MisUnit::loadout` → `UnitInfo::loadout`) picks the class's loadout of that name (case-insensitive; an empty one such as `No Bombs` leaves it unarmed); absent or unknown: its first loadout with depth charges, else the one with the most stores (`AircraftParams::loadout_for`). |
| Flight | `air::flight::fly`: turn at a bank angle (patrol 30°, attack 45° *(guess)*; rate g·tan φ / v), roll 20°/s, climb 5 m/s, descend 12 m/s, accelerate 1.5 m/s² *(guesses, typical of the era's twin-engined aircraft)*, speed between the class's min and max. |
| Patrol | The route's waypoints, then an expanding-square search from the last point (legs 10, 10, 20, 20, 30 km ... *(guess)*, 16 legs, repeated). |
| Fuel | Full = 2 × radius of action; at the start the distance from the base is counted as flown. Burn = distance × max(1, (v / cruise)²). Home when fuel ≤ 1.15 × distance to base + min(50 km, 5 % of the full range) or damage ≥ 50 % *(guesses)*. Base = nearest same-side air base; without one, a point half the radius of action back along the spawn heading *(guess)*. A carrier's aircraft (`AirState::set_carrier`, the campaign's carrier patrols) has the carrier as its base, following her while she is afloat (where she was last afloat once she is gone). Within 1.5 km of the base it lands (`AircraftLanded { ditched: false }`, removed); empty tanks at sea: `ditched: true`. |
| Detection | Eyes: the visual model with the aircraft's height as eye height, capped at the `AI_Visual` set's `MaxRange` *(data, read at load: stock 8000 m, OAE 9000 m, GWX 17 000 m)*. Radar: the class's `.sns` set on the date (`AI_Sensors.dat` `MaxRange`, `MinSurface` *(data: ASV I 8 km / 1.5 m², III 12 km / 0.3, VII 16 km / 0.03)*). Echo = surfaced length × 2.5 m, snorkel 0.5 m², a raised periscope head above the water 0.1 m² *(guesses)*; seen if echo ≥ `MinSurface`, out to max range × min(1, (echo / (16 × MinSurface))^¼) *(radar equation shape, guess)* and the radar horizon 4120 (√h + √h_target); detection builds over 5 s × (1 + r / r_max) *(guess)*. |
| Attack | Once a second, while it has stores: a held, hostile, attackable boat within 20 km *(guess)* → attack. `AircraftAttacking` (the player's "Aircraft attacking!") is sent once per attack, only when the boat holds the aircraft (`sensors`) or the first store falls, not when the aircraft decides to attack; without stores it goes home (guns alone do not make an attack, *guess*). Attackable: surfaced or at periscope depth, or dived less than 30 s ago *(historical: aircraft attacked the swirl of a boat that had just dived)*. Approach at max speed to the lead point at the attack height (patrol height for level bombers, else max(`min_height`, 15 m)); within 3 km, lined up within 30°, a run: stick of min(4, left) stores *(historical: 4–6 per stick)* 18 m apart *(historical)*; release when the impact point (fall time √(2h/g), the aircraft's velocity) is half a stick short of the target plus an along error σ = 30 m + 0.2 × h, across σ = 20 m *(guesses)*; more than 60 m off across: break off and come round. Breakaway to 3 km, then again until the stores are gone, then home. |
| Stores | Fall under gravity from the release velocity. A contact-fused bomb that lands on a hull explodes there (`StoreHit`, `Explosion` at 0.5 m height); anything else becomes a depth charge of `asw` at its depth ± precision (`AirDepthCharge` *(data: depth 10 m, ± 5, fall 5 m/s, impulse 1000)*), so the damage model's shock path applies. `AirLibrary::load` reads `amun_Bomb`/embedded `amun_DepthCharge` from `data/Library` (`Bombs.sim`). |
| Damage | Shells: `effect` (the `AmmoDamageInfo` scale) per hit against the class's hit points; health 0 → `AircraftDestroyed`, falls (`AircraftCrashed` at the sea). |
| Guns | Aircraft guns (own `.sim` `wpn_Cannon`) fire at the boat under attack within 1200 m *(guess)* during the approach and run, with 10 × a steady mount's dispersion and no hits below the water line (see Guns). |

Outputs: `air.view(id)` / `air.views()` → `AircraftView { mode, phase, target, stores, fuel,
health, radar }` (`radar`: the fitted set's name, a shared `Arc<str>`); `air.stores_in_air()` (`FallingStore`: position, velocity, params) for the
renderer; `UnitView` of an aircraft carries `integrity` = its health. Events:
`AircraftAttacking`, `StoreReleased`, `StoreHit`, `AircraftDamaged`, `AircraftDestroyed`,
`AircraftCrashed`, `AircraftLanded`, plus `asw`'s `DepthChargeLaunched`/`Detonated`. An
aircraft's attack on the player raises attention (`EnemyContact`).

Homing torpedoes (`air::homing`; `Tuning::air_homing`, OAE: from 1 July 1943, 600 s,
0.75 of the hull; mod-pack documentation; stock none). From the rule's first day the first
stick of depth charges an aircraft releases on a boat brings one homing torpedo along: it
enters the water at the stick's point of impact, `ENTRY_DEPTH` *(guess 10 m)* down
(`HomingTorpedoDropped`; the player's boat's attention as for an attacking aircraft). It
searches until the rule's time runs out, closing on the boat at `HOMING_SPEED`
*(historical: about 12 kn)* × its hearing: the boat's speed through the water /
`HEAR_FULL_SPEED` *(guess 3 m/s)*, at most 1, so a stopped boat is never found and a slow
one later. Within `HIT_RANGE` *(guess 5 m)* of the hull it hits (`HomingTorpedoHit`) for the
rule's share of the hull's hit points (`damage::collision_hit`: no critical roll, a breach
as for a charge). Saved with the air table. The watch officer says
"Enemy aircraft dropped a homing torpedo, sir!" when it is the player's boat (`Report::
HomingTorpedoDropped`; no data string, ours). Not yet: the aircraft's own torpedo loadouts (GWX's data has a homing torpedo loadout and store library
on one torpedo bomber; it is not read as a homing weapon).

Setup: `mission::finish_scenario` and `spawn_group` call `guns::equip`, `asw::equip`,
`air::equip` (stores and radars for the date). Tests may set `air.set_route`, `set_base`,
`set_stores`, `set_radar`.

Numbers. Synthetic (`tests/air.rs`, stand-in patrol aircraft, 300 m, 7 km from a boat
steaming at 10 kn): attack after 10 s, first release 65 s later, 4 charges in a stick, all
detonate. Real data (`tests/real_combat.rs`, group `real_combat`): stock 13 aircraft classes
(all with bombs or depth charges, 5 with dated radars), OAE 32, GWX 69; stores stock 4 /
OAE 12 / GWX 15; stock missions spawn 22 aircraft (Malta's 8 all airborne after a minute),
OAE 3, GWX 201; no stock single mission has a type-406 air base. Stock Sunderland (8 depth
charges, ASV) from 12 km against a surfaced, non-evading crew-less Type VIIC at 10 kn,
1942-07, 20 seeds: attacked in 20/20 (contact at 76 s); boat sunk 11/20 by the charges
alone, 10/20 with the aircraft's guns strafing; with the boat's two 2 cm fighting back the
aircraft is hit in 20/20 and shot down in 4/20. Historical comparison (order of magnitude,
`notes/manual/enemy-threats.md` and general history): a boat caught on the surface by a
well-flown depth-charge attack was often sunk or badly damaged (roughly a third to a half
of such attacks in 1943); boats that fought it out with flak shot down roughly one aircraft
in five to ten attacks.

To measure in the original: aircraft patrol pattern and heights, radar and visual detection
ranges against a surfaced and a snorkelling boat, attack height and stick size, how long
after a dive an aircraft still attacks, whether aircraft strafe, flak hit rates.
