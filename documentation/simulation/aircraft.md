# Aircraft

## Aircraft

Module `air` (`src/crates/opensh-sim/src/air/`; data: the `.sim` `cmdr_AIAirplane`).
Aircraft are units (`UnitKind::Aircraft`, `ClassParams::Aircraft(AircraftParams)`,
`ShipCategory::Other`) that `air` moves (not physics); `Body::position.y` is the height. No
hull: damage, collisions, sonar, hydrophones and torpedoes ignore them. `AirState` (in
`state.air`) holds one row per unit, the stores in the air and the scenario's air bases.

| Item | Rule |
|------|------|
| Class data | Top speed: the flight model's `max_speed` in the class's `.sim` (`unit_Airplane`'s propulsion, knots; `data::sim_top_speed`, `data::top_speed`), cfg `MaxSpeed` only where the `.sim` gives none (the cfg figure differs: OAE's Catalina 190 kn in its `.sim`, 350 in the cfg). cfg `MinSpeed` (knots; unit Unknown), `MaxRadius` (km), `Length`, `Width` (span), `UnitType`; `.sim` `cmdr_AIAirplane` `min_height`, `level_bomber`; `.zon` largest `Hit_Points` *(data: Catalina 50)*, the damage pool of a class without crash parts; the `.zon` damage boxes with their `Zones.cfg` zones as the aircraft's parts (Damage); cfg `[Loadout N]` + `.eqp` pylons (`B01`.., `T01`..) = stores per loadout, on the unit's fit date ("Underwing stores"); `.sns` `R01` dated radars. Cruise speed = 0.7 × max *(historical: patrol aircraft cruised at 60–75 % of top speed)*; presented area = 0.3 × length × span *(guess)*. |
| Missions | `.mis` `Type` 300..305 spawn aircraft at the unit's `Height` and `Speed`; waypoints keep their `Height`, `Speed` (knots, 0 = keep) and `Loop` jumps; `DeleteOnLastWaypoint` lands the aircraft at its last waypoint. `Type` 406 units are air bases (`mission::AIR_BASE_TYPE`; reading Likely). The mission `Loadout` (`MisUnit::loadout` → `UnitInfo::loadout`) picks the class's loadout of that name (case-insensitive; an empty one such as `No Bombs` leaves it unarmed); absent or unknown: its first loadout with depth charges, else the one with the most stores (`AircraftParams::loadout_for`). |
| Flight | `air::flight::fly`: turn at a bank angle (patrol 30°, attack 45° *(guess)*; rate g·tan φ / v), roll 20°/s, climb 5 m/s (15° in a pull-out), descend 12 m/s (in an attack dive up to the flying speed), accelerate 1.5 m/s² *(guesses, typical of the era's twin-engined aircraft)*, speed between the class's min and max. |
| Patrol | The route's waypoints, then an expanding-square search from the last point (legs 10, 10, 20, 20, 30 km ... *(guess)*, 16 legs, repeated). |
| Fuel | Full = 2 × radius of action; at the start the distance from the base is counted as flown. Burn = distance × max(1, (v / cruise)²). Home when fuel ≤ 1.15 × distance to base + min(50 km, 5 % of the full range) *(guesses)*; damage sends it home only with the extra `aircraft_damage_abort` (Damage). Base = nearest same-side air base; without one, a point half the radius of action back along the spawn heading *(guess)*. A carrier's aircraft (`AirState::set_carrier`, the campaign's carrier patrols) has the carrier as its base, following her while she is afloat (where she was last afloat once she is gone). Within 1.5 km of the base it lands (`AircraftLanded { ditched: false }`, removed); empty tanks at sea: `ditched: true`. |
| Detection | Eyes: the enemy's detection rule (`sensors.md`, Detection rule; its rounds) with the aircraft's height as eye height and the visual record its class's `.sns` links, as ships and boats have theirs (`sensors.md`, Observers): its band and lowest target top *(data, read at load: stock 8000 m; OAE's aircraft record 16 000 m, two classes 9000 m; GWX 17 000 m, one torpedo bomber 30 000 m)*. Radar: the class's `.sns` set on the date (`AI_Sensors.dat` `MaxRange`, `MinSurface`, `MinHeight` *(data: ASV I 8 km / 1.5 m², III 12 km / 0.3, VII 16 km / 0.03)*) by the enemy's radar rule, as the escorts' radar (`sensors-radar.md`, "The enemy's radar rule"; `air::tick::radar_sweep`, `sensors::radar::enemy_rate`): at the aircraft's detection rounds (0.7–1.3 s while a hostile unit is within its sensors' reach, 7–13 s otherwise), on every hostile boat or ship whose seen area (the eyes' rule: hull, tower and raised masts inside the set's band from its `MinHeight` up, `sensors::radar::enemy_echo`; a boat surfaced, or at periscope depth with a mast above the water) exceeds the set's `MinSurface`, within its `MaxRange`, with no radar horizon; the aircraft's height is the aerial (the weather's clutter at that height). The strength is the distance fall-off over the set's range times the `Sim.cfg [Radar]` `Waves factor` and `Enemy surface factor` terms *(data)*, × the clutter's range factor; above the `[Radar]` `Sensitivity` it gives a rate over the `Detection time` *(data)*, and a round of length L catches with 1 − e^(−rate × L), ×200 on a contact its radar holds (at least 50 a second) or its eyes hold. A contact not caught again is kept 3 s after its last detection, then dropped (`sensors::detect::CONTACT_GRACE`). A snorkel shows only through its raised masts' area. |
| Targets | By the role the class's cfg `UnitType` gives (*data*: 300 fighter, 301–303 bomber, dive and torpedo bomber, 304 patrol; `AirRole`); the rules are *our choice* (the data names roles, not tactics). Once a second, while armed, it takes the held hostile target within 20 km *(guess)* it prefers, nearest first among equals: **fighters** hostile aircraft (bombers and patrol aircraft before fighters), then ships, then boats; **bombers** ships, then boats; **patrol aircraft** boats, then ships. What it carries decides what it can attack: a boat any store, a ship only bombs (contact-fused stores; a run on a ship drops bombs only and keeps the depth charges), an aircraft only a fighter with guns that fire (a mount with a shell and rounds). Armed = stores left, or a fighter's guns. A ship stays a target while afloat, an aircraft while flying. Radar also holds ships, by their seen area as a boat's (Detection). |
| Attack | Once a second, while it has stores: a held, hostile, attackable boat or ship within 20 km *(guess)* → attack (Targets). `AircraftAttacking` (the player's "Aircraft attacking!") is sent once per attack, only when the boat holds the aircraft (`sensors`) or the first store falls, not when the aircraft decides to attack; without stores it goes home (guns alone do not make an attack, *guess*). A new attack starts only on a boat surfaced or at periscope depth that its eyes or radar hold. An attack keeps its target, a remembered contact, for the data's `Lost contact time` after the last detection (`Sim.cfg`, `asw.config.lost_contact_time`, OAE 30 min *(data)*), dived or not, as the ships keep a contact: out of sight, the aircraft measures its approach and bombs the dead-reckoned datum (`targets::target_track`, the remembered speed bleeding off as the escorts reckon), not the boat's true position, making its passes while it has stores (`targets::attackable`, `think`). An escort's contact shared with its side reaches armed aircraft too (`asw::escort::share`), at the detection round of the unit that passes it on, the boat reckoned on to that moment, and an attacking aircraft counts as busy with contacts (`asw::busy_with_contacts`). Approach at max speed to the lead point: the reach is 25 s of flight at top speed (`APPROACH_TIME`); beyond half the reach the aircraft is sent to a set height of the reach × tan 15° (`APPROACH_HEIGHT_ANGLE`, about 0.27 × the reach, 670 m at 100 m/s), not its cruise height, climbing or descending to it on the way in; within half the reach it dives straight at a point 1.5° × distance below the target's top (`DIVE_AIM_ANGLE`, about 2.6 % of the distance), so the dive is steep at first (`think::attack_height`). Within half the reach that point leads a ship or boat by her motion over 0.05 × the aircraft's height × (skill + 0.2) s (`think::dive_lead`, `DIVE_LEAD_PER_HEIGHT`, `DIVE_LEAD_SKILL_OFFSET`: a veteran crew at 100 m leads by 5 s, a green one by 2 s); farther out it flies at the target itself. The lead is fixed, not an intercept: a fast target or a low dive leaves the stores behind her. A fighter on an aircraft keeps its intercept lead. The dive begins at half the reach; against a target crossing fast enough that at the drop height this lead would carry the track wider than the cross-track limit (`think::drop_goes_wide`, `drop_height`), it begins earlier by the ground covered at top speed while pitching over (`think::dive_start`, `push_over_time`: 1 s of elevator travel plus the dive angle at 10°/s; `dive_start_on`, shared by the goal and the tick's steering), so the aircraft comes down low enough to let go on the first pass. Once sinking faster than its descent rate it stays in the dive. The top is the target's reference point plus the top of the box of its main model object alone (the first visible root node with a mesh of the unit's own model file, its other parts and added parts left out, `asw::AswState::tops`, from the light scene the read-ahead keeps; without one, every drawn node; a class without a model: a boat's 2.5 m or a ship's 8 m, *guess*), not the deck edge. The dive is steered with the elevator, not a sink-rate limit: the command is 20 · sin(path-angle error) − 15 · pitch rate (rad/s) + 6 · |rudder|, held within ±1 (`flight::elevator_command`, `ELEVATOR_GAIN`, `ELEVATOR_DAMPING`, `ELEVATOR_TURN_PULL`; the point-mass aircraft has no rudder: the term's stand-in is a turn share, 0 on course and growing in a straight line to 1 at 12° of heading error, full beyond (`flight::turn_pull`, `TURN_PULL_FULL`: the rudder command is full beyond about 12° off the nose), less 7.7 × the rate (rad/s) of a turn already under way towards the error (`TURN_PULL_EASE`, *guess*: the rudder eases as the nose swings, so only an error the aircraft is not yet turning to pulls the nose up), so a hard turn pulls the elevator up against up to about 17° of downward path error), so full at about 3° of error; the elevator follows it at 10°/s to ±10° (`ELEVATOR_RATE`, `ELEVATOR_LIMIT`); its force grows with the square of the airspeed, full deflection at top speed turning the path at 10°/s (`flight::pitch_rate`, `PITCH_RATE_FULL`, *guess*: a stand-in); looking at the aim point at most 3 km ahead (`DIVE_LOOK_MAX`), and the dive may sink as fast as the aircraft flies (`flight::fly_with`). The floor acts on the aircraft, not on the aim point (`air::tick`): while attacking it is the larger of 50 m (`ATTACK_HEIGHT_FLOOR`) and the class's `min_height`, after the last store `min_height` alone (50 m when the `.sim` gives none, `air::data`). The approach height is floored, the dive's aim point is not. The aircraft pulls up when its height − 2 × its sink rate falls under 1.1 × the floor (`PULL_UP_SHARE`), climbing to the floor unless its aim is higher; below 0.9 × the floor (`LOOK_CAP_SHARE`) its look-ahead is capped, 100 m just under that line rising linearly to 1 km at sea level (`LOOK_CAP_LOW`, `LOOK_CAP_SEA`); its climbs are weakened below 75 % of top speed and none at 45 % or less (`climb_share`, `CLIMB_FULL_SPEED`, `CLIMB_NONE_SPEED`). There is no hard clamp: a fast dive may sink a little under the floor before the pull-up holds. The drop distance uses the present sink rate. A level bomber keeps its waypoint height (at least that floor) and never dives. Within the reach, lined up within 30°, a run: the aircraft's `level_bomber` setting alone decides the stores: a level bomber drops its whole usable load in one pass as a stick 40 m apart (`LEVEL_STICK_SPACING`), any other aircraft (fighters and dive bombers too) one store per release, several in a pass, and further passes while stores remain. A store is let go only inside the crew's release window around the drop point (the impact point, the fall time from the height with the aircraft's own vertical speed, (v_y + √(v_y² + 2gh)) / g, and its ground speed, judged against the target where she is now, not where she will be: `attack::drop_point`, `drop_miss`): along the track a hard limit of half-width 500 − 450 × skill m (410 m green, 50 m elite; the skill is the unit's `CrewRating` as `asw::crew_skill`), plus 40 m per extra bomb for level bombers (`air::attack::release_half_width`); across the track within 50 m + (1 − skill) × a tenth of the height of the aim point (`cross_limit`), and only with the target ahead and at least 20 m below the aircraft (`in_release_window`; *ours*). Nothing is drawn at random across the track: skill narrows only the window and that limit, and the store leaves from the aircraft with its velocity and falls freely. A level bomber's stick goes at a point drawn early in the window (half a window on average, `early_by`); any other aircraft releases by a chance drawn afresh every moment, after a release as before (no pause), at a rate of the ground speed ÷ half of (the distance left to the drop point + the window), at most 4 a second (`release_rate`, `RELEASE_RATE_MAX`), and only with the target within the larger of 3 s of flight and 250 m (`RELEASE_GATE_TIME`, `RELEASE_GATE_MIN`). Past the target (it no longer ahead): break off and come round; high in the run-in the drop point may lie past the target (a 14 s fall from 930 m) and the run goes on. Breakaway: the pull-out climbs at 15° (`PULL_OUT_ANGLE`, `flight::fly_with`) back to the approach height (a level bomber to its own), out to 1.1 × the reach (`BREAKAWAY_REACHES`), then again until the stores are gone, then home. A fighter on an aircraft flies lead pursuit at the target's height (at least its `min_height`) at top speed, no run; its guns fire within reach (Guns); it chases until the target is down, landed or lost (not held for 120 s), then patrols again. |
| Escorts | An aircraft that holds a hostile boat (surfaced or at periscope depth) tells its side's escorts on patrol within 30 km *(our choice)* each second: they run to the sighting (`asw::escort::report_sighting`, `Investigate`, as for a torpedoed ship's datum). A carrier's aircraft (its carrier afloat) on patrol flies to the datum of the nearest escort of its side hunting (not on patrol) within 30 km of the carrier *(our choice)*, and attacks what it finds there; the boat's radar heard comes first. |
| Stores | Fall under gravity from the release velocity. A contact-fused bomb that lands on a hull explodes there (`StoreHit`, `Explosion` at 0.5 m height); anything else becomes a depth charge of `asw` at its depth ± precision (`AirDepthCharge` *(data: depth 10 m, ± 5, fall 5 m/s, impulse 1000)*), so the damage model's shock path applies. `AirLibrary::load` reads `amun_Bomb`/embedded `amun_DepthCharge` from `data/Library` (`Bombs.sim`). |
| Damage | Part by part (`air::parts`): the model's `.zon` damage boxes (placed through the `.dat` node chain as the ships' zones) whose `Zones.cfg` zone exists are its parts, by the zone's name: wings (`WingsFront`), tail (`WingsBack`, `Rudder`), engines, propellers, fuel tanks (`FuelBunker`), others (smoke, fire and debris markers); each with the zone's `HitPoints`, `Multiplier` and `Armor Level` *(data: stock fighter wings 6–7, engine 5 × 10 with armour 11; heavy bomber wings 30, engines 15; GWX wings 45–180, engines 50–100 × 5: stock fragile, the packs far tougher; stock `PlanePropeller` has no section, so stock propeller boxes are no part)*. A round's burst (`air::shell_burst`, from `guns::flak`) reaches each part by its distance from the burst to the part's box: all of the round's effect within its `MinRadius`, falling linearly to none at its `MaxRadius` (*our reading* of the `AmmoDamageInfo` radii); on a contact the nearest part takes all of it; × the zone's `Multiplier` × the share through its armour (the equipment rule of `damage`: effect against `Armor Level` × `Armor Level Factor` with the `Penetration Threshold`, `[Global Params]`; *our reading* for aircraft: light rounds glance off the stock engines). A damaged aircraft keeps attacking: only the crash rules end a sortie early. With the `aircraft_damage_abort` extra on (`fidelity.md`; off in Faithful) an attacking aircraft at half damage or more breaks off and goes home (`targets::breaks_off`, `ABORT_DAMAGE` *(guess)*). **Crash**: a wing more than half destroyed (`WING_CRASH_SHARE`), the tail as a whole more than half, or the engines and propellers together half gone (`POWER_CRASH_SHARE`), or flying below 2 m while descending (`CRASH_HEIGHT`) → `AircraftDestroyed`, it glides down with its engines off: slows to its slowest flying speed and sinks along a glide of 0.14 rad, about 1 in 7 (`GLIDE_ANGLE`, *guess*), `AircraftCrashed` at the sea. Health (views, `AircraftDamaged`, the damage trails) = 1 − how near the parts are to a crash (the worst of a wing's share, the tail's and the power's over their limits). A class without wing, tail, engine or propeller parts (the stand-ins) keeps one pool: its hit points, a burst's effect by the fall-off at its presented radius (all of it on a contact), down when spent. Damage per part is saved with the air table. |
| Guns | Aircraft guns (own `.sim` `wpn_Cannon`, every one of them: a gun block whose declared total runs up to 2 bytes past its chunk is read bounded by the chunk, with a framing diagnostic told once at `info` with the file's kind and the gun's node (`guns::data`), as one OAE bomber's ventral turret is (tests `real_controllers_aircraft_gun_blocks_decode`, `real_units_aircraft_mount_the_guns_of_their_own_sim`); the `.eqp`'s library guns on the fit date) fire at the target under attack (a surfaced boat, a ship, or the aircraft a fighter chases) within 1200 m *(guess)* during the approach and run; otherwise the gunners fire at the nearest held hostile aircraft within that reach (*our choice*: bombers' turrets against fighters), with 10 × a steady mount's dispersion and no hits below the water line (see Guns). A rocket rail fires all its rounds as one salvo, in the same step, once a sortie (`guns::fires_as_salvo`): known by its data, not its name (*our reading* of the data), as a surface mount (`type` 0) whose `clip_size` holds every round it carries, more than one, each on a launcher of its own (the clip no larger than its `Fire.Muzzles`) *(data: OAE's and GWX's 3-inch rails 4 muzzles, `clip_size` 4, 4 rounds, `recoil_time` 1 s, `reload_time` 29 s; the 5-inch rails 3 of each; GWX's own-`.sim` rails on one patrol bomber 4 of each; every machine gun carries more rounds than muzzles)*. The rail carries no more than the salvo, so after it the mount is silent for the rest of the sortie; on any other unit the same mount fires round by round. Test `guns::firing` `an_aircrafts_rocket_rail_fires_its_four_rounds_as_one_salvo_then_none`. |

Outputs: `air.view(id)` / `air.views()` → `AircraftView { mode, phase, target, stores, fuel,
health, radar }` (`radar`: the fitted set's name, a shared `Arc<str>`); `air.stores_in_air()` (`FallingStore`: position, velocity, params) for the
renderer; `UnitView` of an aircraft carries `integrity` = its health. Events:
`AircraftAttacking`, `StoreReleased`, `StoreHit`, `AircraftDamaged`, `AircraftDestroyed`,
`AircraftCrashed`, `AircraftLanded`, plus `asw`'s `DepthChargeLaunched`/`Detonated`. An
aircraft's attack on the player raises attention (`EnemyContact`).

Homing torpedoes (`air::homing`): a pack option, `pack_air_homing_torpedoes` (`fidelity.md`;
off in every profile unless set), with the data set's rule `Tuning::air_homing` (the profile's
`[AIRCRAFT]` keys: OAE from 1 July 1943, 600 s, 0.75 of the hull; stock none; whether the
first month is June or July 1943 is not settled). With the switch on and from the rule's first
day, the first stick of depth charges an aircraft releases on a boat brings one homing torpedo
along: it enters the water at the stick's point of impact (`HomingTorpedoDropped`; the player's
boat's attention as for an attacking aircraft). While its search lasts (the rule's 600 s), at
every check (`air.homing_check_interval`, 1 s *(guess)*) it reaches the boat with the chance
1/64 *(reference)*; there it hits when a whole-number draw of 0 to 15 times the boat's own
speed in knots reaches 28 *(reference)*, else it misses and is spent (`homing::hits`): a
stopped boat is never hit, one at 2 kn by 2 draws in 16, at 8 kn by 12 in 16. A hit
(`HomingTorpedoHit`) costs the rule's share of the hull's hit points (`damage::collision_hit`:
no critical roll, a breach as for a charge). A saved data torpedo that homes (`air::torpedo`)
hunts the same way only with the switch on. Saved with the air table. The watch officer says
"Enemy aircraft dropped a homing torpedo, sir!" when it is the player's boat (`Report::
HomingTorpedoDropped`; no data string, ours).

### Underwing stores

An aircraft's bombs and depth charges are its loadout's `B` and `T` pylon links on its fit
date (`air::data::store_links`, `air::equip_units`; "Fit date" in `missions.md`), torpedoes
left to the next section (*data*: OAE dates both kinds of pylon). A link is a store
(`data::is_store_link`) when the air library has it or its name says bomb or depth charge
(an unknown one takes a stand-in, `AirLibrary::store`); a link that is a gun of the gun
library is not: OAE's `3InchRocketGB` rails (a `wpn_Cannon` of its gun library: 4 rounds a
rail, its own shell) are fitted as the aircraft's guns on the same date
(`GunLibrary::unit_guns`, `GunLibrary::is_gun`) and fire as the aircraft's guns do (Guns:
at the target of its run, within the strafing reach; each rail's four rounds as one salvo), never dropped. OAE's `Rocket_rack1`
is a bare mesh with no weapon in the data: carried as nothing. A class without a `.eqp`
keeps its undated loadout list. In OAE the Beaufighter's `Bomb100Kg` pair gives way to
rockets on 2 November 1942, the Martlet's and Wildcat's to rocket rails, the Swordfish's
bombs to rockets on 2 April 1943; GWX has rocket guns on four classes and no dated stores;
stock neither. Test `real_combat_aircraft_underwing_stores_follow_the_fit_date` (all
three sets: no gun carried as a store; OAE's dated loadouts and rocket classes).

### Aircraft torpedoes

An aircraft's torpedoes are bomb-type stores or guns, never running torpedoes
(the release drops only
bomb-type stores). A loadout's torpedoes
are the `.eqp`'s `T` pylon links that name a torpedo (`data::names_torpedo`: `torp` or a
homing name; OAE hangs bombs and rockets on `T` pylons too: "Underwing stores" below), dated
per pylon and chosen by the unit's fit date ("Fit date" in `missions.md`); a class without
cfg loadouts carries its `.eqp`'s basic set. Only GWX has any:

- A link that is a gun mount of the gun library is a gun (`air::loadout` skips it,
  `guns` mounts it): GWX's `AiR_torp_rack` and `AiR_torp_rack_FIDO`, whose library file
  beside the `.sim` holds their own `wpn_Cannon` controllers (`GunLibrary::mounts`: each
  root link → the guns of its subtree; the drop barrel's shell speed of nearly 0, its AP
  `Dummy_drop_shell` ×5 and HE drop shell ×1, and the rack barrel's 1000 m/s, 4389 m,
  `VTcannon_shell` 120–180 AP 100 ×10, *data*). Five GWX classes carry such racks; the
  Avenger changes from the plain to the `FIDO` rack on 1 March 1943.
- Any other link (`AirTorpedo`) is a bomb-type store (`AirLibrary::torpedo_store`): contact
  fuse, the torpedo's own damage record (`Bombs.zon`: 100–200, AP 15, radius 0.5–20 m), the
  smallest bomb's fall and splash. It is flown in and released like a bomb, under the same
  floor (Attack), and goes for ships and surfaced boats as a bomb does; a homing name changes
  nothing. The Italian torpedo bomber's `Torpedo` loadout holds only a dummy store in the
  data and carries nothing.

The running aerial torpedo (`air::torpedo`, `AirTorpedoDropped`, `AirTorpedoHit`,
`air.torpedo_runs()`) is kept only so older saves load; no loadout makes one now.

Checked: `tests/it/air_combat.rs` (synthetic: GWX's `AirTorpedo` store from 6 km against a
stopped 130 m ship, `min_height` 50 m: let go at 69–150 m in the dive, 16–88 m from her, no
run; deterministic and restored while falling; a `FIDO`-named one a contact bomb too),
`real_combat_aircraft_torpedoes` (stock and OAE none; GWX: 5 torpedo bombers, 5 rack links
mounted as guns, 1 bomb-type store; 15 attacks on a stopped merchant: 3 let the store go,
3 fired a rack, no torpedo runs), `real_combat_aircraft_torpedo_racks_follow_the_fit_date`
(the Avenger's dated rack).

Setup: `mission::finish_scenario` and `spawn_group` call `guns::equip`, `asw::equip`,
`air::equip` (stores and radars for the date). Tests may set `air.set_route`, `set_base`,
`set_stores`, `set_radar`; `air.stores(id)` and `air.route(id)` read them back.

Numbers (the detection figures below are still to be measured under the radar rule
above). Synthetic (`tests/it/air.rs`, stand-in patrol aircraft,
300 m, 7 km from a boat steaming at 10 kn): attack after 10 s, first release 65 s later, 4 charges in a stick, all
detonate. Air combat (`tests/it/air_combat.rs`, synthetic): a bomber's 4-bomb stick on a
stopped 130 × 17 m ship from 6 km (figures from before the approach height, the dive and the
release rule above; to be measured again); a patrol aircraft with only
depth charges leaves a ship alone; given a ship and a boat it holds both of, a bomber takes the ship and a
patrol aircraft the boat; a fighter 3 km behind a patrol bomber chases and hits it in 4/4,
the bomber's gunners firing back in 4/4; an unarmed patrol aircraft's sighting sends an
escort 28 km off to the boat (without it the escort knows nothing); a carrier's aircraft whose
patrol leads away flies to its escort's hunt (15 km from the boat after 2 minutes against
27 km); a boat crossing at speed gets the stores within three passes
(`a_boat_crossing_at_speed_gets_her_stores_within_three_passes`). With the flight model's
top speed and the lead, drop and dive rules above (OAE Catalina, skill 0.8, 12 seeds, a
surfaced boat; first release on the first pass / mean passes for the whole load / mean
first release): side-on at 0 kn 12 of 12 / 2.1 / 121 s, at 10 kn 11 of 12 / 2.2 / 117 s,
at 17 kn 11 of 12 (one on the third) / 4.0 / 116 s; along her course at 0, 10 and 17 kn
12, 12 and 11 of 12 / 2.1–2.5 / 112–121 s. Before these rules (the cfg's top speed, an
intercept lead, the drop judged on the future place) the Catalina flew at 180 m/s instead
of 98, let go from 300–450 m and missed by 28–345 m, flew into the sea now and then, and
needed six passes (about 567 s) on a boat crossing at 17 kn. In the built-in air scenario
(`--scenario air`, OAE, a stopped boat, 8 seeds) the first stick now destroys the boat in
4 of 8 (87–93 s; before 0 of 8). The boat's flak manned and ordered to fire at will in one
batch fires at an attacking aircraft in all three data sets
(`real_gunfire_boat_flak_at_aircraft`: first round 5 s after the aircraft comes within the
selection range in stock and OAE, 9 s in GWX); against an attacking Catalina it fires
517–873 rounds in 300 s with 5–16 hits. The classes fly at their flight models' top speed
(`real_combat_aircraft_fly_at_their_flight_models_top_speed`: the Catalina 190 kn in all
three sets). Real data (`tests/it/real_combat.rs`, group `real_combat`): stock 13 aircraft classes
(all with bombs or depth charges, 5 with dated radars), OAE 32, GWX 69; stores stock 4 /
OAE 12 / GWX 15; stock missions spawn 22 aircraft (Malta's 8 all airborne after a minute),
OAE 3, GWX 201; no stock single mission has a type-406 air base. Stock Sunderland (8 depth
charges, ASV) from 12 km against a surfaced, non-evading crew-less Type VIIC at 10 kn,
1942-07, 20 seeds: attacked in 20/20 (contact at 76 s); boat sunk 11/20 by the charges
alone, 10/20 with the aircraft's guns strafing; with the boat's two 2 cm fighting back the
aircraft is hit in 20/20 and shot down in 4/20. Historical comparison (order of magnitude,
general history): a boat caught on the surface by a
well-flown depth-charge attack was often sunk or badly damaged (roughly a third to a half
of such attacks in 1943); boats that fought it out with flak shot down roughly one aircraft
in five to ten attacks.

To measure: aircraft patrol pattern and heights, radar and visual detection
ranges against a surfaced and a snorkelling boat, attack height and stick size, how long
after a dive an aircraft still attacks, whether aircraft strafe, flak hit rates.
