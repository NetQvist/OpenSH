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
| Ignition | A zone past its data start share (`#Fire_small, 40` → 40 % of its hit points) ignites (*data*). Fuel zones (bunkers, oil cargo, `Custom` with `CargoInt` 2 or tankers without one) past 30 % *(data-derived guess: the big fire's start)* ignite with 30 % per hit (one roll per ship and tick, *guess*); freight holds past 60 % with 30 % *(guess)*. Zones whose top is more than 0.5 m under water never ignite. |
| Named effects | Every `Effect<n>=#name, percent` line of a zone is kept (`ZoneDef::effects`; `Zones.cfg` header: the damage percent the effect starts from). When a tracked zone's damage share reaches the percent, a `ZoneEffect { unit, zone, position, name }` event is raised once per zone and effect (`Row::effects_done`, saved); `#Fire_*` names stay the fire model's. The presentation resolves the name in the particle library and logs an unknown one once. Zones with only such effects or with `Critical` are tracked but do not burn (`BurnZone::burns`). Zone lines without a `#name` are logged once and skipped. |
| Cargo explosions | Ammunition zones past their hit points (from hits or heat) and fuel zones past them from a hit (oil heated in a tank burns rather than bursts, *guess*; otherwise a burning T2 cooked off tank by tank and broke in 7 min, against the 4 h afloat of `real_damage_stock_sinking_times`) explode once: `CargoExploded`, an `Explosion` of hit points × `AmmoForceMultiplyer` (or `FuelForceMultiplyer`) in effect units (*data*) that hits other hulls in range normally and the ship itself in its girder (critical roll, no new hole, *guess*). Ammunition then always burns big; fuel by its chance. |
| Boats | A hit on a compartment starts a small fire with a chance by compartment (stern torpedo room 5 %, motors 20 %, diesels 30 %, aft quarters 5 %, control room 10 %, radio room 10 %, forward quarters and bow room 5 %) × min(1, effect / 30) *(guess)*. |
| Growth | Intensity 0..1 grows logistically: start 0.15 / 0.3 / 0.5 (small / big / oil), rate 1/180, 1/120, 1/45 per second *(guess)*. Fuel: small 20 min, big 40 min, bunker 1 h, freight hold 1.5 h, oil cargo 4 h at full intensity, then it dies down (60 s) *(guess)*. A zone that goes under water goes out. |
| Spread | Once a second a fire heats every other zone within 25 m: 0.25 × intensity × min(1, (3 m / gap)²) effect units per second *(guess)*; heat ignites without a roll (a full fire lights a neighbouring small-fire zone in under a minute and cooks off an ammunition bunker in a few minutes), except fuel zones: heat lights a fuel zone past 30 % only if its one roll (10 % per zone, *guess*) says so, tuned so one torpedo amidships sets a loaded tanker's oil alight in about a third to a half of runs (*guess*: no source; our history notes give no rate; listed in `open-values.md`). The data's own fire-effect start shares stay as they are. |
| Damage | Hull girder 0.1 charge units per second × intensity *(guess: an hour of one full fire costs about a fifth of a 6000 t freighter)*, the ship's fires together capped at the load of one full fire *(guess: burning tankers stayed afloat for hours; the T2 hit once floats for 4 h in `real_damage_stock_sinking_times`)*; in a boat 0.3 per second to the compartment and its systems, and each 10 s a 30 % chance × intensity of a 20-point burn to a man in it *(guess)*. |
| Fighting | Boats: the damage-control team puts a fire out with a 90 s time constant × efficiency (the local crew alone slower, none while silent, as leaks; *guess*). Warships: 900 s. Merchants do not fight fires *(guess)*. `FireOut` when the intensity falls under 0.02. |
| Boats in burning oil | A surfaced boat inside a burning patch takes 1 charge unit per second × intensity on its hull (a VIIC is lost in about 18 min; *guess*) and every 10 s a 50 % × intensity chance that a man on the bridge or at the deck gun is burnt (20 points; *guess*). Diving ends it. |
| Night | A burning unit lights itself: in the visual range the darkness loss is cut by 0.9 × its glow (strongest fire, small fires half, or the burning oil it spilled; *guess*), so a ship fully ablaze is seen nearly as far as by day. |
| Burning oil | An oil fire on a zone holed below the waterline, on a flooding ship, or a keel break on a ship with any fuel zone (at the break, `break_fires`) spills burning oil: a patch at the waterline that spreads at 0.3 m/s to 0.4 × the ship's length, is out 110 s after the spill (*data*: the particle library's burning-oil generator `LifeTime`, 110 s in all three sets, `notes/formats/controllers/dat-particle-generator.md`; read by the executable at load and handed to the simulation, `FireState::set_oil_life`, `OIL_LIFE` without it; each patch keeps its full-intensity time, `BurningOil::burn`; fits the observed oil still burning by the C2 after her sections had gone, `notes/observed/combat/sinking.md`): full for 80 s, dying down over the last 30 s (`OIL_FADE`, *our choice*). A burning zone that goes under also spills, but oil from a ship whose patch still burns within its reach feeds that patch (one fire on the water per wreck, its clock not restarted). At most 64 patches. A sunk ship's hull fires go out as their zones go under (a zone's top 0.5 m under water); a burning ship broken by a hit has no fire left on the hull about 40 s after her loss and nothing burning on the sea 110 s after her last hull fire went out (`a_sunk_ships_fires_and_burning_oil_end`). |

Numbers (`tests/it/fire.rs`, synthetic): a torpedoed 10 000 t tanker caught fire in 7 of 20
seeds and spilled burning oil in 7; a shell burst on deck cargo lit the freighter (peak 0.84
after 10 min, burnt out within 6 h); a boat fire is out after 341 s with a normal team; an
ammunition bunker cooked off breaks a destroyer; a surfaced boat in burning oil loses 10 % of
its hull in 2 min; at night a burning tanker is seen from 11 km, unlit from 3 km. Real data
(`tests/it/real_fire.rs`, stock-path convoy mission, the first tanker, one torpedo amidships 4 m
deep, 30 min, 20 seeds): every run starts fires at once (the data's `#Fire_small`/`#Fire_big`
zones next to the hit pass their start shares, kept as data); the oil goes up (burning oil on
the sea) in stock `OTMS` 12 of 20, OAE `OTMS` 4 of 20 (40 % together); the GWX `NECT` has no
fuel zones and never does. None sank within 30 min.
History: many torpedoed tankers burned (petrol cargoes almost always), many with crude or
fuel oil did not; no fire rate is in our notes, so all rates are guesses.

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
