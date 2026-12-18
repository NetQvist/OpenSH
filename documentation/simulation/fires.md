# Fires

## Fires

Module `fire` (`src/crates/opensh-sim/src/fire/`). Fires on ships, cargo explosions, burning
oil on the sea, and the named effects of a boat's rooms (a boat never burns). Runs every tick
after `damage`.

**Data.** `data/Zones.cfg` (`notes/content/rules/damage-zones.md`): per zone `HitPoints`,
`Multiplier`, `CargoType` (`None`/`Ammo`/`Fuel`/`Custom`) and the effects `#Fire_small, N` /
`#Fire_big, N` (the effect plays from N % damage, the file's own comment); globals
`CargoExplosionRange` (stock 25 m, mods 15); `AmmoForceMultiplyer` and `FuelForceMultiplyer` are in the file but not used (6.8). The `.zon` `ZonesCtrl` boxes of each ship (`notes/formats/zon.md`;
`Type` = zone id) are placed in model space through the paired `.dat` node chain; touching boxes
of one zone (gap under 2 m) merge into one burn zone. A zone is burnable if it has a fire effect
or a cargo type. Mission `CargoInt` (`notes/formats/mis/README.md`: 0 freight, 1 ammunition, 2 oil)
says what the `Custom` zones hold.

| | stock | OAE | GWX |
|-|-:|-:|-:|
| Zones / burnable (fire effect, fuel, ammo, custom) | 190 / 39 (8, 9, 18, 4) | 227 / 44 (11, 7, 16, 11) | 210 / 46 (10, 8, 20, 8) |
| Ship classes with `.zon` burn zones | 49 of 56 (16.4 each) | 185 of 200 (13.2) | 167 of 186 (13.3) |
| Zone span / hull length, median | 0.93 | 0.89 | 0.92 |
| Tankers with fuel or cargo zones | 3 of 3 | 14 of 16 | 8 of 10 |

**Fallback zones** (classes without burnable boxes; *guesses*): merchants get cargo holds
(`Custom`), deck-cargo zones (hit points 20, small fire from 40 %, the stock `Load` zone) except
tankers, and a fuel bunker (100, × 5); warships ammunition bunkers at ± 0.3 length (50, × 5) and
a deck zone. A fallback zone's blast volume is a share of L × B × T standing in for one data box (`FALLBACK_BLAST_SHARE`: bunker 0.02, magazine 0.015, hold 0.09, tanker tank 0.02; fitted to the stock boxes, bunkers 0.008–0.03, magazines 0.005–0.05, tanks 0.012–0.056, holds 0.06–0.14), not the whole space the zone covers. Submarines: their compartments (`damage::BOAT_COMPARTMENTS`), which never burn
(below, "Boats").

| Step | Rule |
|------|------|
| Hits | Every explosion, shell burst and depth-charge shock that the damage model applies to a hull (not collisions) damages the burn zones near it: effect = charge × torpedo effect / 2000 (*data*: the set's torpedo effect, the mean of `Torpedo.zon`'s records, stock and OAE 150, GWX 134.8, is the damage model's reference charge 2000; `damage::EffectScale`, read at load) with the explosion falloff from the point to the zone box, × the zone's `Multiplier`. |
| Ignition | No dice roll (`twoteam/behaviour_spec_two_team.md` 6.6 (A), 6.7 (A)). A ship zone with fire lines (`#Fire_small, 40` → 40 % of its hit points) starts its fire when its damage share reaches the first line (*data*). Fuel bunkers, oil cargo and freight holds have no guessed ignition: they burn only where the data gives their zone a fire line (stock `[FuelBunkers]` has none, only `Critical`). Zones whose top is more than 0.5 m under water never ignite. A hull break lights the zones near it at once (`break_fires`; observed, `notes/observed/combat/sinking.md`). Boat compartments keep a chance per hit (below). |
| Named effects | Every `Effect<n>=#name, percent` line of a zone is kept (`ZoneDef::effects`; `Zones.cfg` header: the damage percent the effect starts from). When a tracked zone's damage share reaches the percent, a `ZoneEffect { unit, zone, position, name }` event is raised once per zone and effect (`Row::effects_done`, saved); `#Fire_*` names stay the fire model's. The presentation (`opensh-present` `effects/events.rs`) plays the data's effect of that name (`DataEffectSet::zone_effects`, the library nodes of the set's `Zones.cfg` names, matched ignoring letter case) at the zone, carried with the hull (its place in the ship's frame fixed from the first snapshot after the event); a later line of the same zone ends the zone's earlier effect (a higher line takes over, `twoteam/behaviour_spec_two_team.md` 6.6 (A); the sim raises lines in file order, so a later event is the higher line); an unknown name is logged once and skipped. Zones with only such effects or with `Critical` are tracked but do not burn (`BurnZone::burns`). Zone lines without a `#name` are logged once and skipped. |
| Cargo explosions | Ammunition and fuel zones (`CargoType`, or `Custom` by the mission's cargo) that a hit takes past their hit points explode once (twoteam/behaviour_spec_two_team.md 6.8 (A)); heat never sets one off (there is none). `CargoExploded` carries a charge from the zone's size: strength = half the box volume (m3) of the one data box the zone came from (twoteam/behaviour_spec_two_team.md AI 8.2 (A): each box its own zone; holds merged for fire keep their largest box's volume, `BurnZone::blast_volume`) × a fixed factor (ammunition ×2, fuel and custom ×1; constants *spec*) × a 60-140 % spread (seeded per unit, tick and zone), converted to damage-model units; the data's force multipliers are never applied (twoteam/behaviour_spec_two_team.md 6.8 (A), corrected). The blast hits other hulls within its **reach**, `CargoExplosionRange` (*data*) × the factor × √(strength ÷ 100) (a 4 m ammunition cube: 40 m in stock, 24 m in OAE and GWX), with the explosion falloff, and the ship itself in its girder (critical roll, no new hole, *guess*). Its whole strength adds to her own hull damage (our reading of 6.8, open question): a stock merchant whose bunker a torpedo sets off breaks within 0.2–1.8 min (KSS blast 776 units, Liberty 2 391 against hull 2 968 with the torpedo's 2 000 already in, T2 3 343 against 4 694, liner 12 180 against 4 992; `real_damage_stock_sinking_times`), while a hit that sets off no zone leaves a large freighter 25 min. `CargoExplosionEffect { unit, position, effect, size, reach }` always follows: the set's `[Global Params]` explosion line (`AmmoExplosion`, `FuelExplosion`; stock `#Splinter_explosion` and `#oil_explosion`) or, where the line is missing (GWX comments out the fuel one), `#Splinter_explosion`; `position` is the top centre of the zone's box; `size` is the zone box's size (cube root of its volume). The present side (`opensh-present` `effects/events.rs`) resolves `effect` in the particle library (names registered with the zone effects) and plays it at `position` unscaled, once at its library size (twoteam/behaviour_spec_two_team.md 6.8 (A); `size` and `reach` act in the simulation only); an unknown name is logged once. A blast does not light the zone: its own fire line does. |
| Boats | The player's boat never catches fire (twoteam/damage_control_spec_two_team.md 2.1 (A, D): no boat section of `Zones.cfg` carries a fire line in any set; no observation of a boat fire, `notes/observed/`): her compartment zones have no fire, hits start none, and `FireState::ignite` refuses them (a fire in one from an older save goes out at once). Each compartment zone carries its set's other effect lines (`Zones.cfg` `Effect<n>`, by the boat's own compartment zone ids, `fire::set_boat_compartments`, which reads `Zones.cfg` at `damage::load_equipment`; stock `[CommandRoom]` `#dc_bubbles, 30`, OAE and GWX also `#Oil_trace, 20`; `[DieselEngineRoom]` `#dc_bubbles, 10`, `#Oil_trace, 20`; `[Quarters2]` `#dc_bubbles, 50`; the other rooms `#dc_bubbles, 30`; *data*, spec 2.2). Once a second `fire::boat_effects` compares each room's structure damage (`DamageState::location_damage`, which repairs bring down) with its lines, dived and surfaced alike: the line with the highest percent reached plays, and each time that changes `ZoneEffect` names it (a lower line takes over again as repairs bring the room under a higher one); below the lowest line the effect stops (`ZoneEffectStopped { unit, zone }`) and starts afresh once the room is damaged past it again (twoteam/damage_control_spec_two_team.md 2.2 (A)). The presentation plays them as any zone effect (bubbles and an oil slick seen from outside) and releases a stopped one, which dies away. |
| Size | A ship zone's fire is as big as its damage is far past the line it has reached (twoteam/behaviour_spec_two_team.md 6.7 (A)): intensity from 0.15 (small) or 0.3 (big) at the line's share to 1 at full damage over at least 20 % of the hit points (`FIRE_SPAN_MIN`, *guess*; `zone_fire`). The highest fire line reached takes over (a `#Fire_big` line after a `#Fire_small` one changes the kind and raises `FireStarted` again). A hull break's fire keeps its own size as the least. Fires do not grow on a clock, spread to neighbours, cook off ammunition or burn out; a zone that goes under water goes out. |
| Spread | None (6.7). A fire does not heat other zones; the only effect of a burning ship zone besides its look is the hull damage below. |
| Damage | Hull girder 0.1 charge units per second × intensity *(guess: an hour of one full fire costs about a fifth of a 6000 t freighter)*, the ship's fires together capped at the load of one full fire *(guess: burning tankers stayed afloat for hours; the T2 hit once floats for 4 h in `real_damage_stock_sinking_times`)*. |
| Fighting | Ships do not fight their fires (and boats have none). |
| Boats in burning oil | Burning oil on the sea is a sight only: a boat inside a burning patch takes no damage and no man on deck is burnt (twoteam/damage_control_spec_two_team.md 2.3 (A)). |
| Night | A burning unit lights itself: in the visual range the darkness loss is cut by 0.9 × its glow (strongest fire, small fires half, or the burning oil it spilled; *guess*), so a ship fully ablaze is seen nearly as far as by day. |
| Burning oil | An oil fire on a zone holed below the waterline, on a flooding ship, or a keel break on a ship with any fuel zone (at the break, `break_fires`) spills burning oil: a patch at the waterline that spreads at 0.3 m/s to 0.4 × the ship's length, is out 110 s after the spill (*data*: the particle library's burning-oil generator `LifeTime`, 110 s in all three sets, `notes/formats/controllers/dat-particle-generator.md`; read by the executable at load and handed to the simulation, `FireState::set_oil_life`, `OIL_LIFE` without it; each patch keeps its full-intensity time, `BurningOil::burn`; fits the observed oil still burning by the C2 after her sections had gone, `notes/observed/combat/sinking.md`): full for 80 s, dying down over the last 30 s (`OIL_FADE`, *our choice*). A burning zone that goes under also spills, but oil from a ship whose patch still burns within its reach feeds that patch (one fire on the water per wreck, its clock not restarted). At most 64 patches. A sunk ship's hull fires go out as their zones go under (a zone's top 0.5 m under water); a burning ship broken by a hit has no fire left on the hull about 40 s after her loss and nothing burning on the sea 110 s after her last hull fire went out (`a_sunk_ships_fires_and_burning_oil_end`). |

Numbers (`tests/it/fire.rs`, synthetic): a shell burst on deck cargo lights the freighter's zone at the same size on every seed and the fire stays that size; a torpedoed tanker without fire lines never catches fire by chance; a boat's compartment never burns, and her damaged command room plays its `#dc_bubbles` line once its damage passes 30 %; an ammunition bunker blast breaks a destroyer; a surfaced boat in burning oil takes no harm; at night a burning tanker is seen farther than an unlit one. The oil spills of earlier versions' real-data runs (`tests/it/real_fire.rs`) came from the guessed fuel ignition and no longer apply: oil spills now follow hull breaks and the data's fire lines.


**API for the game.** `Snapshot::unit(id).fires: Vec<FireSpot>` (`zone`, `position` in model
space: engine frame +X starboard, +Y up, −Z bow, the render model's frame, a fixed random spot on the top of
the zone's box (the box's size only sets how far the spot can wander); `size` = half size of
the burning area in metres, the same for every fire (`fire::SPOT_SIZE`, *guess*: the zone's own fire and smoke are
sized by the damage level, carried by `intensity`, and not by the zone's box; twoteam/behaviour_spec_two_team.md 6.8 (A)); `intensity` 0..1; `kind` Small/Big/Oil) and `burning_oil:
Vec<BurningOil>` (`position` mission frame at sea level, `radius`, `intensity`, `since`); the
oil of units taken out of the scenario is `Snapshot::removed_oil`, and
`Snapshot::burning_oil()` gives every patch in unit order with its place among its unit's.
`fire::world_position(body, model)` / `model_position` convert. Events `FireStarted { unit,
zone, position (mission frame), kind }`, `FireOut { unit, zone }`, `ZoneEffect { unit, zone,
position, name }` (a zone's other named effect, below), `CargoExploded { unit,
position, strength }` (an `Explosion` follows). State: `state.fire.spots(id)`, `burning(id)`,
`zones(id)`, `glow(id)`, `oil()`, `oil_of(id)`, and for scripts `ignite(id, zone, kind)`,
`add_burning_oil(source, position, max_radius, since)`.

**Lifeboats and the crew leaving a sinking ship.** See "Hazards and aftermath" (survivors:
OAE and GWX only; stock has no lifeboat models).

Gaps: fires use no oxygen; a burning ship does not light up other ships near it; deck cargo (`CargoExt`) does not change the zones.
