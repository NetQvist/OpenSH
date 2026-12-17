# Fires

## Fires

Module `fire` (`src/crates/opensh-sim/src/fire/`). Fires on ships and boats, cargo explosions
and burning oil on the sea. Runs every tick after `damage`.

**Data.** `data/Zones.cfg` (`notes/content/rules/damage-zones.md`): per zone `HitPoints`,
`Multiplier`, `CargoType` (`None`/`Ammo`/`Fuel`/`Custom`) and the effects `#Fire_small, N` /
`#Fire_big, N` (the effect plays from N % damage, the file's own comment); globals
`CargoExplosionRange` (stock 25 m, mods 15), `AmmoForceMultiplyer` (stock 4, mods 1.5),
`FuelForceMultiplyer` (0.5). The `.zon` `ZonesCtrl` boxes of each ship (`notes/formats/zon.md`;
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
a deck zone. Submarines: their 8 compartments (`damage::BOAT_COMPARTMENTS`).

| Step | Rule |
|------|------|
| Hits | Every explosion, shell burst and depth-charge shock that the damage model applies to a hull (not collisions) damages the burn zones near it: effect = charge × torpedo effect / 2000 (*data*: the set's torpedo effect, the mean of `Torpedo.zon`'s records, stock and OAE 150, GWX 134.8, is the damage model's reference charge 2000; `damage::EffectScale`, read at load) with the explosion falloff from the point to the zone box, × the zone's `Multiplier`. |
| Ignition | No dice roll (`twoteam/behaviour_spec_two_team.md` 6.6 (A), 6.7 (A)). A ship zone with fire lines (`#Fire_small, 40` → 40 % of its hit points) starts its fire when its damage share reaches the first line (*data*). Fuel bunkers, oil cargo and freight holds have no guessed ignition: they burn only where the data gives their zone a fire line (stock `[FuelBunkers]` has none, only `Critical`). Zones whose top is more than 0.5 m under water never ignite. A hull break lights the zones near it at once (`break_fires`; observed, `notes/observed/combat/sinking.md`). Boat compartments keep a chance per hit (below). |
| Named effects | Every `Effect<n>=#name, percent` line of a zone is kept (`ZoneDef::effects`; `Zones.cfg` header: the damage percent the effect starts from). When a tracked zone's damage share reaches the percent, a `ZoneEffect { unit, zone, position, name }` event is raised once per zone and effect (`Row::effects_done`, saved); `#Fire_*` names stay the fire model's. The presentation (`opensh-present` `effects/events.rs`) plays the data's effect of that name (`DataEffectSet::zone_effects`, the library nodes of the set's `Zones.cfg` names, matched ignoring letter case) at the zone, carried with the hull (its place in the ship's frame fixed from the first snapshot after the event); a later line of the same zone ends the zone's earlier effect (a higher line takes over, `twoteam/behaviour_spec_two_team.md` 6.6 (A); the sim raises lines in file order, so a later event is the higher line); an unknown name is logged once and skipped. Zones with only such effects or with `Critical` are tracked but do not burn (`BurnZone::burns`). Zone lines without a `#name` are logged once and skipped. |
| Cargo explosions | Ammunition and fuel zones (`CargoType`, or `Custom` by the mission's cargo) that a hit takes past their hit points explode once (twoteam/behaviour_spec_two_team.md 6.8 (A)); heat never sets one off (there is none). `CargoExploded` carries a charge of hit points × `AmmoForceMultiplyer` (or `FuelForceMultiplyer`) in effect units (*data*; *guess* that the size follows the hit points); the blast hits other hulls within its **reach**, `CargoExplosionRange` × the cargo's force factor (stock 25 × 4 = 100 m for ammunition, × 0.5 = 12.5 m for fuel; OAE and GWX 15 × 1.5 = 22.5 m, 7.5 m; *data*), with the explosion falloff, and the ship itself in its girder (critical roll, no new hole, *guess*). `CargoExplosionEffect { unit, position, effect, size, reach }` follows when the set's `[Global Params]` names the cargo's own explosion effect (`AmmoExplosion`, `FuelExplosion`; stock `#Splinter_explosion` and `#oil_explosion`; GWX's fuel line is commented out, so no event and no fireball for its fuel blasts); `size` is the zone box's size (cube root of its volume). The present side (`opensh-present` `effects/events.rs`) resolves `effect` in the particle library (names registered with the zone effects) and plays it at `position` scaled by `size / 4 m` (clamped 0.5 to 3, *our choice*); an unknown name is logged once. A blast does not light the zone: its own fire line does. |
| Boats | A hit on a compartment starts a small fire with a chance by compartment (stern torpedo room 5 %, motors 20 %, diesels 30 %, aft quarters 5 %, control room 10 %, radio room 10 %, forward quarters and bow room 5 %) × min(1, effect / 30) *(guess)*. |
| Size | A ship zone's fire is as big as its damage is far past the line it has reached (twoteam/behaviour_spec_two_team.md 6.7 (A)): intensity from 0.15 (small) or 0.3 (big) at the line's share to 1 at full damage over at least 20 % of the hit points (`FIRE_SPAN_MIN`, *guess*; `zone_fire`). The highest fire line reached takes over (a `#Fire_big` line after a `#Fire_small` one changes the kind and raises `FireStarted` again). A hull break's fire keeps its own size as the least. Fires do not grow on a clock, spread to neighbours, cook off ammunition or burn out; a zone that goes under water goes out. Boat fires keep a growth model: logistic, start 0.15, rate 1/180 per second, fuel 20 min then dying down in 60 s *(guess)*. |
| Spread | None (6.7). A fire does not heat other zones; the only effect of a burning ship zone besides its look is the hull damage below. |
| Damage | Hull girder 0.1 charge units per second × intensity *(guess: an hour of one full fire costs about a fifth of a 6000 t freighter)*, the ship's fires together capped at the load of one full fire *(guess: burning tankers stayed afloat for hours; the T2 hit once floats for 4 h in `real_damage_stock_sinking_times`)*; in a boat 0.3 per second to the compartment and its systems, and each 10 s a 30 % chance × intensity of a 20-point burn to a man in it *(guess)*. |
| Fighting | Boats: the damage-control team puts a fire out with a 90 s time constant × efficiency (the local crew alone slower, none while silent, as leaks; *guess*); `FireOut` when the intensity falls under 0.02. Ships do not fight their fires. |
| Boats in burning oil | A surfaced boat inside a burning patch takes 1 charge unit per second × intensity on its hull (a VIIC is lost in about 18 min; *guess*) and every 10 s a 50 % × intensity chance that a man on the bridge or at the deck gun is burnt (20 points; *guess*). Diving ends it. |
| Night | A burning unit lights itself: in the visual range the darkness loss is cut by 0.9 × its glow (strongest fire, small fires half, or the burning oil it spilled; *guess*), so a ship fully ablaze is seen nearly as far as by day. |
| Burning oil | An oil fire on a zone holed below the waterline, on a flooding ship, or a keel break on a ship with any fuel zone (at the break, `break_fires`) spills burning oil: a patch at the waterline that spreads at 0.3 m/s to 0.4 × the ship's length, is out 110 s after the spill (*data*: the particle library's burning-oil generator `LifeTime`, 110 s in all three sets, `notes/formats/controllers/dat-particle-generator.md`; read by the executable at load and handed to the simulation, `FireState::set_oil_life`, `OIL_LIFE` without it; each patch keeps its full-intensity time, `BurningOil::burn`; fits the observed oil still burning by the C2 after her sections had gone, `notes/observed/combat/sinking.md`): full for 80 s, dying down over the last 30 s (`OIL_FADE`, *our choice*). A burning zone that goes under also spills, but oil from a ship whose patch still burns within its reach feeds that patch (one fire on the water per wreck, its clock not restarted). At most 64 patches. A sunk ship's hull fires go out as their zones go under (a zone's top 0.5 m under water); a burning ship broken by a hit has no fire left on the hull about 40 s after her loss and nothing burning on the sea 110 s after her last hull fire went out (`a_sunk_ships_fires_and_burning_oil_end`). |

Numbers (`tests/it/fire.rs`, synthetic): a shell burst on deck cargo lights the freighter's zone at the same size on every seed and the fire stays that size; a torpedoed tanker without fire lines never catches fire by chance; a boat fire is out after 341 s with a normal team; an ammunition bunker blast breaks a destroyer; a surfaced boat in burning oil loses 10 % of its hull in 2 min; at night a burning tanker is seen farther than an unlit one. The oil spills of earlier versions' real-data runs (`tests/it/real_fire.rs`) came from the guessed fuel ignition and no longer apply: oil spills now follow hull breaks and the data's fire lines.


**API for the game.** `Snapshot::unit(id).fires: Vec<FireSpot>` (`zone`, `position` in model
space: engine frame +X starboard, +Y up, −Z bow, the render model's frame; `size` = half size of
the burning area in metres; `intensity` 0..1; `kind` Small/Big/Oil) and `burning_oil:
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
