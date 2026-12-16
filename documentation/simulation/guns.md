# Guns

## Guns

Module `guns` (`src/crates/opensh-sim/src/guns/`: `mod.rs` state, orders and views,
`constants.rs`, `targeting.rs`, `firing.rs` (the tick and one
round: aircraft or surface target, laid then struck), `hand.rs` the player's hand on a
mount (Player's hand, below), `sites.rs` land sites, `shells.rs`
landing rounds; data notes `notes/formats/sim/weapons.md`
`wpn_Cannon`, `notes/formats/zon.md` `AmmoDamageInfo`; manual
`notes/manual/deck-and-flak-guns.md`). `GunState` (in `state.guns`) holds each unit's
mounts and the shells in flight; `GunLibrary::load(vfs)` reads every library `wpn_Cannon`,
`amun_Shell` and `AmmoDamageInfo` of `data/Library`; `guns::equip(vfs, state, date)` fits
every unit from its `.eqp` links on the date plus its own `.sim` guns. At a career patrol the
player's guns are then the career fit's (`guns::fitted::fit_player`, `campaign/careers.md`
"Fitted guns").

| Item | Rule |
|------|------|
| Mount data | `type` 0 surface / 1 anti-aircraft; `shell_speed`; `recoil_time` = between rounds of a clip, `clip_size`, `reload_time` = between clips (a clip of 1: the reload is the round time) *(data: 8.8 cm 4 s, 2 cm 20 rounds at 0.215 s + 5.5 s)*; `Range` at `angle`; traverse arc and speed; `ammo_storage` AP / HE / AA / SS rounds *(data: 8.8 cm 120 / 0 / 40 / 5)*. Without data: stand-ins (`GunParams::stand_in_*`). A rate the data leaves out comes from the bore (`fallback_round_time`, *guesses* after historical practical rates: 20 mm 0.25 s a round, 37–40 mm 0.6 s, 3-inch 3 s, 4-inch 4 s, 4.7–5.5-inch 5 s, 6-inch 7.5 s, 8-inch 10 s, heavier 30 s; no bore: AA 0.6 s, surface 5 s): a missing `recoil_time` within a clip, and a one-round clip with neither `recoil_time` nor `reload_time` (none of the firing mounts of the three sets needs it; before, a missing `recoil_time` was 1 s). `Fire.effect` names the muzzle effect (the particle library's `$MGun_muzzle_flash`, `$Gun_muzzle_flash`, `$Big_muzzle_flash`, …; `GunParams::muzzle_effect`), which the game sounds as the gun's report (`documentation/audio.md`). |
| Props | The mods fit directors, range finders, radar aerials, torpedo-tube props and sirens as `wpn_Cannon` mounts so they train on targets: rounds in the magazine but no shell link (*data*: OAE 51, GWX 30 of the library mounts, stock none; e.g. 60 s "reload", `recoil_time` 0, a 50 m/s "shell"). A magazine slot without a shell never fires (`GunParams::fires`, `pick_ammo`); such mounts still train and are left out of a ship's gun reach (`surface_reach`). Before, they fired: an OAE Bourrasque's range finders loosed a round a minute each with the big gun's report. |
| Ballistics | Quadratic drag k fitted per gun so the range at the data's angle equals the data's range (`RangeTable`, 0.25° steps); time of flight and descent angle by range *(physics; 8.8 cm: 2 km in about 3 s)*. |
| Stations | Boats: deck and flak (crew compartments of the same names). Usable surfaced, manned (crew model: efficiency > 0; without a crew model the `Man` order's flag), no dive pending. A boat not surfaced cannot man, lay or fire them, and her `Man` flags clear however she went under (a forced dive or flooding as well as a dive order), so the guns are manned again after surfacing (`guns::tests`). Ships: always manned; aircraft: always. |
| Weather limit | The order to man a gun is refused while the wind is above the boat's `StormConditions` wind (`.cfg` `[Properties]`, `<max wind m/s>,<max rain 0..1>`; *data*: stock 7 m/s on every boat, OAE 7–13, GWX 8–13; `guns::manning`, read by `equip`): one cutoff, no gradual penalty, and men already at the guns stay and fire (observed in play: not washed off). Refusals: the gunner's "Cannot man the deck gun! Sea is too rough, sir!" / "... flak gun! ..." (strings 712 / 713, `CrewRefusal::DeckGunRoughSea` / `FlakRoughSea`); moving men to the guns on the crew page: "Cannot man the guns while in rough waters!" (404). That the key is the deck-work limit is our reading (*Likely*; the data's comment names the two values, the sets' readme calls them the boats' storm parameters). The rain value is used too: precipitation at the boat above it refuses the order (`simulation/sensors.md`, "Deck work"). Confirmed by observed: in stock (and OAE, which keeps 0.1) any established rain keeps the gun crews below; GWX's 0.4 allows light showers; the gun can be manned only at the start and end of a shower, while the rain builds up or dies away, so rain must ramp (`PRECIP_RATE`, none to heavy in 20 minutes) rather than switch on at full strength. Per-boat values (wind m/s, rain): stock 7, 0.1 on every boat; OAE II 7, VIIB 8, VIIC and IX 9, XXI 13, rain 0.1; GWX II 8, VIIB and VIIC 10, IXB/IXC 11, IXD2 12, rain 0.4. Without the data or a modelled sea: WMO sea state 4 and above (`GUN_SEA_LIMIT`, *guess*). |
| Orders | `Command::Guns(GunCommand)`: `Man { station, manned }` (with a crew = the crew order `Man`/`ToQuarters`), `Target { station, target }`, `TargetSite { station, site }` (a land site; `simulation/land-defences.md`, "Shooting at sites"), `Mode { station, Hold / FireAtWill }`, `Ammo { station, kind }`. The player's boat starts on Hold; AI units fire at will. A shell type other than the one in the breech (an `Ammo` order, or the ordered kind running out) costs one reload cycle (the clip reload; a one-round clip: its round time) before the first round of the new type (observed in play); nothing before the first round. |
| Crew orders | The watch officer's orders (all *our choice*; not saved, like the hand-set range; only the player's boat gets them in practice): `Engage { station, range }`: fire at will only within the range: short and medium are `CrewAI.cfg` `[CrewAI] Cannon range 1 / 2` and `AA guns range 1 / 2`, long the `Cannon` / `AAGuns Selection Range` (*data*: deck stock 1000 / 3000 / 8000 m, OAE 2000 / 4000 / 10 000, GWX 1500 / 5000 / 15 000; flak stock 500 / 1000 / 2000, OAE 1000 / 2000 / 4000, GWX 1000 / 3000 / 6000; `guns::CrewGunnery`; our reading from the stock manual, which gives exactly these, `notes/content/rules/sim.md`; `range 3` unused); the interface names an order by the manual's ladder value (`DECK_ENGAGE_RANGES` 1000 / 3000 / 8000, `FLAK_ENGAGE_RANGES` 500 / 1000 / 2000, `notes/manual/officer-orders.md`) and the simulation sets the data's (`CrewGunnery::engage_range`); the least of it, the default open-fire range and the gun's reach; an ordered target beyond it is not engaged until it closes; `None` restores the default. `Aim { station, aim }` (deck gun, ships only): `Hull` lays at 0.5 m (`AIM_HEIGHT`), `Waterline` at 0, `CommandDeck` at 0.3 x the hull height (`COMMAND_DECK_AIM`, *guess*, below the 0.4 share shells can hit), `Weapons` as `Hull` with the chance a hull hit strikes a gun mount x3 (`WEAPONS_AIM_MOUNT_FACTOR`, *guess*); AI laying is untouched. `AirTargets { priority }`: among aircraft in range `Any` the nearest, `Fighters` the nearest of unit type 300, `Bombers` of 301..=303, `Closing` the nearest whose range is shrinking, else the nearest of all. `StationView` carries `engage`, `aim` and `air` back. |
| Targets | Ordered target first (any ship, surfaced boat or, for flak, aircraft); fire at will: the player's flak → nearest held hostile aircraft within `CrewAI.cfg` `AAGuns Selection Range` *(data: stock 2000 m, OAE 4000, GWX 6000)*; player deck gun → nearest held hostile ship within `Cannon Selection Range` *(data: stock 8000 m, OAE 10 000, GWX 15 000)*, both also within the gun's reach (the held contacts come from the unit's busy tracks, `SensorState::held_by`, not a walk over every unit); AI surface guns → held surfaced hostile boats within `Sim.cfg [AI Cannons] Max fire range` *(data: stock 6000 m, OAE 20 000 m, GWX 31 000 m)*; AI ships' AA guns have one open-fire distance, `[AI AA guns] Max fire range` *(data: stock 1000 m, OAE 2500 m, GWX 3500 m)*, for aircraft and a surfaced boat alike, aircraft first (`notes/observed/combat/flak.md`). The AI's open-fire distances are not held back by the gun's rated range: a round aimed beyond it flies at the table's longest range and falls short in the water (the player's guns stay within their range). Merchants hold fire until alerted (`ai::alarm`: attacked, or, if armed, on sighting a surfaced hostile boat within their guns' reach; observed: an armed merchant engaged the surfaced boat before any shot). Inside the mount's training arc. Ammunition: the ordered kind, else HE → AP → AA against ships, AA → HE → AP against aircraft. |
| Player's hand | `guns::hand` (`GunCommand::Lay { station, lay: Some(GunLay { mount, bearing, elevation }) }`, `GunCommand::Fire { station }`; the game's gun stations, `documentation/game/controls.md` "Guns"). The player lays one mount of a station (its index among the station's mounts); that mount's crew chooses no target and does not fire until `Lay { lay: None }`. The mount trains towards the bearing at the data's traverse speed (never through the dead zone of a limited arc; a bearing outside the arc is held at the nearer limit, `train_towards`) and elevates at the same rate (*ours*: the data has no elevation speed) within the data's elevation limits. A `Fire` holds the trigger 0.25 s (`TRIGGER_HOLD`, *ours*): a press fires one round of a slow gun, a held key's repeats keep a clip gun firing. Rounds, clips, reload, the change of kind and the loaders' rate (crew efficiency) are the crew path's; a station not usable (not manned, dived) neither trains nor fires. A round goes where the gun points: an aircraft whose position after the time of flight lies within its presented radius (plus half a fused AA round's burst) of the round's path (dropped by gravity) is hit; else the range from the elevation (the range table; below 1° a drag-free flat trajectory from the muzzle height) and the first ship or surfaced boat whose outline the fall crosses (the side below its top at the near face, or down through the top), else the water; laid above the table's angle of maximum range it bursts at the gun's reach. Only the gun's own dispersion and the sea's scatter it (the aim is the player's). The mounts' poses are in `StationView::mounts` (`MountPose`: train, elevation, traverse arc, elevation limits, `hand`). Not saved (the game lays again each frame). Tests `guns_hand::*` (`tests/it/guns_hand.rs`): laid on a merchant at 1.5 km 12 of 12 rounds strike, laid 20° off or at 900 / 2500 m none; training 90° at 10°/s takes 9 s and holds 30° elevation at the limit; no crew, no fire; the crew holds while the player lays and fires again once given back; led by hand the stand-in 20 mm hits a crossing aircraft in 4 of 4 passes. |
| Laying | On a new target: training time (arc / traverse speed) + 5 s *(guess)*, a range estimate error σ = 5 % of the range *(guess)* that halves with every round (spotting the fall of shot). Rate × crew efficiency (at least ¼). |
| Surface fire | Errors: across σ = r (0.002 + 0.001 × sea state) + 0.1 × crossing travel in flight; along σ = r (0.005 + 0.003 × sea state) *(guesses)*; both ÷ crew factor. Height at the target = 0.5 m aim + along error × tan descent. Hit if within the presented half width (aspect-weighted length/beam) and between 1 m below the waterline and the top (ships 0.4 × hull height; boats casing 1.3 m *(historical)*, tower within ±4 m up to its top from the model, `SubmarineParams::tower_height`: stock VIIC 5.72 m *(data)*, else 4.7 m *(historical)*); else a splash where the round meets the water. The fate is drawn when fired and applied at the arrival tick (`Shell.impact`). |
| Hits | Charge = effect (uniform MinEF..MaxEF) × reference charge / torpedo effect *(data: the mean of the set's `Torpedo.zon` records, read at load, `damage::EffectScale`: stock and OAE 150, GWX 134.8; one torpedo = one reference charge)*; hole diameter from the gun's calibre (`GunParams::calibre`, *data*: the bore in the library name, `88mm`, `2cm`, `5in38`, `4_7Inch`): 1 calibre for AP (solid shot punches about its bore), 3 calibres for HE, AA and star (a burst in plating) *(guesses: 20 mm AP 0.0003 m², 8.8 cm AP 0.006 m², HE 0.055 m², 5-inch AP 0.013 m²)*; without a calibre in the name `MinRadius` *(guess)*. Ships: structure damage = 0.1 × charge (`damage::SHELL_STRUCTURE`, *guess, tuned so a small merchant takes 50–70 hits*) plus a breach at the hit point if at or below the waterline band; boats (`damage::boat_shell_hit`): a hit below the 0.8 m waterline band (`SHELL_WATERLINE_BAND`, *guess*, fitted to the observed stock hull loss of 10–17 % in ten minutes; the boat's saddle tanks and pressure hull stand at the waterline) damages the compartment there by the round's effect on the zone's `HitPoints` scale (effect × share through the armour × 2.5, `shell_compartment_damage`; *data*: every boat zone's `Multiplier` is 1 and the zones carry no other hole or flooding factor, so an OAE 5-inch effect of 300 through 0.75 of the armour takes about 0.6 of a 400-point compartment) and one item inside it 0.1 × charge; only that waterline damage, from hits 0.2 m up or lower, makes the compartment's hole (the shared `Row::hole`, saved, which only shell and shock add to), and water comes in by the zones' rule past `Critic Flotation` (observed: the hole grows only by hits at or below the waterline; the battery and fuel zones, `Flotability` 0, never flood and no shell reaches them: the hull's eight strips are the floodable rooms); above the band the casing or tower takes the burst: its gear and men, never the compartment or the hull's points (a casing hit reaches the deck gun over the compartment and, through the armour, one item inside it; only a tower hit reaches the bridge and flak gear: the observed reports under shell fire were the rooms and their machinery, *our reading*) (observed; `SHELL_CASING_LIMIT`, the casing's share of a compartment, is gone). **Armour:** a round's penetration is held against the hull's armour level × the armour factor with the equipment's share rule (*data*: the round's `AmmoDamageInfo` `AP`; the class `.zon` `ColisionableObject` `ArmorLevel` — Type VIIC stock 25, OAE and GWX 10; `Zones.cfg` "armour compared with the projectile's penetration", `[Global Params] Armor Level Factor` 4 and `Penetration Threshold` 0.2 in every set: stock 100, the packs 40; `damage::equipment::HullArmour`, `DamageState::hull_share`, loaded with the player's equipment): AP at or above it, all of the round's hull damage; short of it the share AP / (level × 4) while that is at least 0.2; under that none. Stock: 20 mm (AP 9) nothing, 8.8 cm and 3-inch (22) 0.22, 4-inch and 4.7-inch (25) a quarter, the 8-inch coastal twin (50) half, 15-inch (65) 0.65; the packs: OAE 20 mm (11) 0.275, GWX 20 mm (9) 0.225. Observed: stock shore batteries hurt the hull. A round short of the threshold does no hull, compartment or leak damage and wounds nobody inside; it can still damage the bridge, flak and deck gun items and wound the men there (observed: a hit that fails the armour check does no hull-integrity damage; 20 mm alone never sinks a surfaced boat in any set, boats are lost to main guns, ramming or diving too damaged). **Equipment armour:** each item's zone carries its own `Armor Level` (`Zones.cfg`, *data*; stock / OAE: periscopes 25 / 5, motors 25 / 10, bow tubes 20 / 5, hydrophone and UZO 15 / 5, radio, radar and pumps 10 / 5), held against the round's effect × the same factor (`EquipmentDef::armour`, `equipment::Penetration` from `[Global Params]`): a round reaching armour × factor does its full damage to the item; short of it, the share effect / (armour × factor) while that is at least the `Penetration Threshold` (0.2 in every set), none below *(our reading of the threshold; observed: in stock light rounds mostly glance off, under OAE's thin equipment armour the boat is torn apart outside the pressure hull but stays afloat)*. The stand-in Type VII table carries no armour. The same file's `Hit_Points` (VIIC stock 250, packs 500) × 4 (`HULL_POINT_HIT_POINTS`) becomes the hull's hit points. A round that gets through wears the hull by its effect × its share × 4 only when it lands in a hull compartment: the strip of upper hull at the waterline (below 0.8 m, `SHELL_WATERLINE_BAND`) or under water; a tower or casing hit damages the bridge, flak or deck-gun gear and may wound the men there but takes nothing from the hull or its compartments (observed: hull integrity falls only when a round that passes the armour lands in a hull compartment). At most 0.1 of the hull per minute since the first hit plus one (`SHELL_WEAR_STOPGAP`: **a stopgap, not a value**; without it OAE's merchant guns sank the boat in 2–4 min on every seed, against the observed 3–5 min badly hurt; to be replaced by an observed OAE run); worn to its hit points the hull is holed beyond saving and floods as a broken one. A hit at the waterline (below 0.2 m, `SHELL_WATERLINE_HOLE`, *guess*) holes its compartment to the sea by the compartment damage it did (`Row::open_to_sea`, shared with the depth-charge shock); water comes in by the zones' rule (observed; *data*: each set's `Zones.cfg` `Critic Flotation`, `FloodingTime`, `Flotability`; `Row::hole_inflow`): only once the holed share passes `Critic Flotation` (stock 0.1–0.3, the packs 0.01–0.03), then at the holed share × the compartment's volume / `FloodingTime` (stock 120 s, the packs 80–140 s); a compartment without flotation never floods; a destroyed one floods whatever height it was hit at. Hits higher up damage the compartment and its gear without opening it. Solid shot strikes down to 0.2 m below the waterline (`guns::UNDERWATER_HIT`, *guess*, was 1 m); rounds well short splash. The old opening guesses (`SHELL_PRESSURE_HULL`, `SHELL_OPENING_MAX`, `SHELL_CASING_CHARGE`) are gone. One exposed item (bridge, flak, deck gun) takes 0.25 ×; shells start no fires on a boat. Every hull hit may wound (chance 0.15 × effect / 5, at most 0.5, `guns::wound_crew`): a tower hit a man on the bridge or at the flak, a casing hit one at the deck gun, a hit below the casing one in the compartment behind it *(all guesses; fitted on stock to the observation and checked on the packs against the observed ceiling, see the numbers below)*. Aircraft rounds hit only above the water. |
| AI gunnery | AI ships' rounds (not the player's, not aircraft) take the data's spread instead of the crew errors across the line of fire: a uniform angle within ± `Max error angle` *(data: `[AI Cannons]` stock 3°, OAE 4°, GWX 3°; `[AI AA guns]` 5°)* × the crew's spread factor plus the sea term. **Rate of fire** (`notes/observed/combat/flak.md`), in three layers: the gun's round time within a volley, ready-use load and reload (data, above); before each volley a random pause, uniform up to `Max fire wait` *(data: cannons stock 12 s, OAE / GWX 6 s; AA stock 7 s, OAE 4 s, GWX 6 s)* × the crew's pause factor, after the reload; a volley is at most 10 rounds (`VOLLEY_MAX`), so a long flak magazine fires in bursts of 10 with a pause between. **Crew rating**: the mission unit's `CrewRating` 0–4 (default 3) → skill (r + 1) / 5 = 0.2 / 0.4 / 0.6 / 0.8 / 1.0, one skill per unit for its guns and its ASW crew (`asw::Skill::from_rating`, `asw::crew_skill`, set by the mission loader through `asw::set_crew_rating`); pause factor 1.2 − skill = 1.0 / 0.8 / 0.6 / 0.4 / 0.2 (`skill_pause_factor`); spread factor 1 − skill = 0.8 / 0.6 / 0.4 / 0.2 / 0, elite dead on (`skill_error_factor`). On a surfaced boat they lay, for each volley, on a random point of what she shows above the water (`notes/observed/combat/flak.md`; `guns::silhouette_aim`, shore batteries alike): the conning tower with its platforms (8 m long, `TOWER_HALF`, from the casing at 1.3 m to the model's tower top) or the casing and upper-hull strip (her length, waterline to 1.3 m), each by its area seen from the side (a VIIC: about a quarter tower), the volley's rounds scattered round it by the bearing error above and a vertical error σ = 0.0015 rad × range (`AI_ELEVATION_ERROR`) for the default rating, scaled by the spread factor over the default's (green 4 ×, elite none) *(guesses: without it every round fell at the waterline and none reached the bridge)*. **Ranging:** an AI surface gun finds the range of a new target by the fall of shot: its bearing and elevation errors start at 10 × and fall linearly to 1 × over its first 40 volleys at that target (`AI_RANGING_START`, `AI_RANGING_VOLLEYS`, `ranging_factor`; counted in volleys, so a faster gun finds the range sooner; reset when the mount takes a new target) *(guess, fitted to the observed first damage 3–6 min after a stock merchant opens fire at 900 m; the stock 4.7-inch needs about 4½ min)*; light flak (role anti-aircraft) walks its tracer on and has no ranging *(our choice)*. **Damaged mounts:** a badly damaged mount (health ≤ 0.3, `MOUNT_DISABLED`) fires its ready-use load and falls silent, reloading only once repaired. A boat's mount takes the lowest health of its station's equipment (deck gun, flak); a ship's mount loses charge / 500 of its health when a hull hit strikes it, 15 % of hull hits striking one mount at random (`MOUNT_HIT_CHANCE`, `MOUNT_HIT_POINTS`, *guesses*; ships have no mount positions). A hull hit lands on the first part of the outline along the line of fire (the tower for boat hits above the casing). `AiGunnery::load` reads `Sim.cfg` when `equip` first loads the library. |
| Player stock | The player's boat is stocked from `data/Cfg/Basic.cfg`, not from the guns' magazines (`guns::stock`): its `[SUBMARINE_AMMOn]` row for the year names the deck gun's (`M01`) and the flak mounts' (`A01`, `A02`, …) `[AMMO_TYPEn]`, whose `AP`/`HE`/`AA`/`SS` give the rounds *(data: stock 8.8 cm 40 AP / 160 HE / 40 star, 2 cm 1000; OAE 8.8 cm 0 / 220 / 20; GWX 17 / 208 / 0)*; a kind the gun has no shell for stays empty, one the type does not list gets none. Observed in the original stock game: the deck gun's page shows 40 of the chosen kind, the flak's 1000. Test `real_shelling_player_gun_stock`. |
| Air fire | Hit probability = 1 − exp(−a²/2σ²), a = √(area/π) (+ half the round's `MaxRadius` for AA rounds), σ = d (0.05 + 0.001 × sea state) + 0.25 × crossing travel in flight *(guesses; a few per cent of rounds hit at 1 km, historical order of magnitude for hand-trained light flak)*, ÷ crew factor; hit → `air::hit` with the round's effect. Misses burst in the air near the aircraft. |
| Diving | Nothing holds a dive for the deck (no wait for the gun crews; observed in stock: the dive starts at once and takes as long with or without guns manned, `notes/observed/handling/dive-sequence.md`). The crews stay at the guns until she leaves the surface, then go below with no loss (`crew`); a dived boat's guns are unmanned and must be manned again after surfacing. No delay option: the realism options are the data's own (`notes/content/rules/realism.md`). |

Outputs: `guns.mounts(id)` (`Mount`: gun, station, rounds per slot, `target()`, `fired`),
`guns::station_views(state, id)` → `StationView { station, guns, manned, ready, mode,
target, ammo, rounds, firing, clip, loaded }` for the gun page; `guns.shells` (`Shell`: origin, end,
fired/impact ticks, outcome) for tracers and splashes. Events:
`GunFired { unit, mount, position, target, time }`, `ShellHit { shooter, target, position }`,
`ShellBurst { position, air }`. The crew's guns-firing flags
(`Crew::set_guns_firing`) follow the player's stations.

Numbers. Synthetic (`tests/guns.rs`): stand-in 8.8 cm against a stopped 78 m merchant
(2300 t) broadside at 1.5 km: 52–71 rounds, nearly all hits, sunk after 3.5–5 min; a 4-inch
on a stand-in escort against a stopped surfaced boat at 1.5 km, 5 min, 10 seeds: 69 hits in
294 rounds (at 3 km the laying on the tower gives about 1 hit in 270).
Real data (`real_combat`): stock Type VIIC 8.8 cm (750 m/s, 2 km in 2.9 s, a round every
4 s; stocked from `Basic.cfg` with 40 AP / 160 HE / 40 star, the gun's own magazine has
AP 120 / AA 40 / star 5 and no HE) against the stock C2 freighter (`KLS`, 140 m, 6200 t)
stopped broadside: at 1.5 km 130–139 rounds, 123–129 hits, sunk after 9 min; at 3 km
178–200 rounds, 123–135 hits, sunk after 12–23 min (before the `Basic.cfg` stock, with AP
only: 160 hits and 31–40 min at 1.5 km). Historical: a 8.8 cm gun action
against a lone merchant of 2000–6000 GRT took some 30–150 rounds and often an hour or
more, and was sometimes finished with a torpedo. The 1942 Type VIIC fit loads in all three
sets (8.8 cm plus two 2 cm). Stock missions: 278 of 344 units carry guns, OAE 107 / 137,
GWX 2472 / 2959.

Shelling of the boat (`tests/shelling.rs`, synthetic 4-inch on a C2-sized merchant at
900 m, 10 min, 4 seeds, default veteran crew): afloat at 6 min; a boat still afloat at 10 min
is level with no compartment destroyed (one seed of four is lost between 6 and 10 min, which
is judged right against a veteran crew). Real data
(`real_shelling_ten_minutes_at_900_m`, seeds 1–4, the slice's VIIC and C2, stopped broadside
at 900 m, the boat surfaced and stopped; the C2 sees the boat, is alerted about 15 s in and
makes 7 kt 60 s later; a stock C2 has no gun in its `.eqp`, so the stock Liberty's 4.7-inch
stands in, as the observed stock merchant had one deck gun; each boat with its set's
compartment hit points, hull armour and hull points). Times are the first hit / first leak /
first casualty; then integrity, flooding and men down at 3, 5 and 10 min:
- stock (armour 100; the 4.7-inch's effect 12–30 never reaches it): 67–73 rounds, 7–8 hits,
  first hit 54–126 s, no leak, men down on 3 of 4 seeds (bridge and deck crews); integrity
  1.00 throughout. Observed in the original stock game: first
  damage at 3–6 min, hull 93 % at about 5 min, 83 % with flooding at about 6 min, still 83 %
  at 9 min; another run 90 % at 13 min. **Open conflict**: with the observed armour rule and
  the data no stock merchant round can touch the hull, yet the observed hull lost 7–17 %
  (perhaps the original compares the round's penetration, 20–25, with the armour level 25,
  or the observed hull figure counts something else).
- OAE (armour 40; 5-inch AP 35–400, HE 80–250, 3-inch AP 10–250, 20 mm 5–40): 1770–1900
  rounds, 89–118 hits; first hit 19–38 s, leak 118–258 s, casualty 41–109 s; integrity
  0.66–0.81 at 3 min, 0.49–0.62 at 5 min, 0.12–0.41 at 10 min, afloat on every seed; held
  by the stopgap (without it sunk at 118–241 s).
- GWX (armour 40; 5-inch AP 20–80, HE 17–45, 3-inch AP 8–50, 20 mm 0.3–7): 1770–1850
  rounds, 101–133 hits; first hit 28–51 s, leak 119–239 s on 3 seeds, casualty 28–92 s;
  integrity 0.83–0.96 at 3 min, 0.69–0.87 at 5 min, 0.41–0.87 at 10 min; afloat. Lighter
  than the observed ceiling (its 20 mm never and its 5-inch only sometimes reach the armour).
- `real_shelling_dive_after_hits` (dive to 40 m at Standard 90 s in): stock 0–2 hits before
  she is under, OAE 24–29, GWX 17–29; every boat survives but one GWX seed (sunk at 575 s).
- With the crew-rated rate of fire and spread (first reading, since replaced
  by the observed table; the default rating 3 laid within 0.44 of `Max error angle`): stock 74–80
  rounds, 14–17 hits, integrity 1.00; OAE 917–1554 rounds, 202–264 hits, first hit 17–23 s,
  leak 68–141 s, integrity 0.65–0.79 at 3 min, 0.22–0.60 at 5 min, 0.00–0.22 at 10 min,
  **sunk at 342 s and 514 s on 2 of 4 seeds** (within the observed ceiling of not lost
  before 5 min, past the earlier "afloat on every seed"; the stopgap is not refitted); GWX
  1465–1498 rounds, 184–219 hits, integrity 0.83–0.96 / 0.59–0.77 / 0.22–0.50, afloat. Dive
  test: stock 3–4 hits before she is under, OAE 46–77 (one seed sunk at 227 s), GWX 35–53.
  The figures above are from before.
- With the observed crew table (default rating 3: skill 0.8, spread 0.2 of the
  angle, pause up to 0.4 of `Max fire wait`): stock 89–90 rounds, 22–29 hits, integrity
  1.00; OAE 895–1531 rounds, 338–558 hits, first hit 17–18 s, leak 39–109 s, integrity
  0.65–0.69 at 3 min, **sunk on every seed: 234, 263, 461, 491 s** (two before 5 min, the
  test's ceiling, so `real_shelling_ten_minutes_at_900_m` fails on OAE; a
  loss after 6–9 min is judged right; the stopgap is not tuned to it); GWX 1100–1717 rounds, 416–506
  hits, integrity 0.70–0.77 / 0.50–0.59 / 0.05–0.25, afloat. Dive test: stock 5–10 hits
  before she is under; OAE 152–162, every boat lost after the dive (316–605 s; the test's
  "usually survives" fails); GWX passes.
- Unchanged by the equipment armour and the shared skill scale: the hull
  figures are the same to the round. The 20 mm never passes the hull armour (OAE effect
  5–40 against 40); every hull and leak loss comes from the merchant's 5-inch and 3-inch
  (in OAE seed 1, 49 such hits of 558), which a veteran crew now lays within 0.2 of the
  error angle.
- With the penetration rule for the hull (Armour above; before it the same
  run gave stock 1.00 throughout, OAE sunk at 234–491 s, GWX 0.05–0.25 at 10 min and
  afloat): stock 89–90 rounds, 22–29 hits, first leak 55–247 s, integrity 0.65–0.88 at
  3 min, 0.67–0.73 at 5 min, **0.51–0.62 at 10 min** (no flooding to speak of, afloat and
  level; below the test's 0.75 bar from the observed 7–17 %: the stock check fails); OAE
  661–1223 rounds, 229–473 hits, integrity 0.32–0.63 at 3 min, sunk at 205–452 s (seed 4
  at 205 s, 5 s inside the 210 s floor: fails); GWX 1029–1515 rounds, 394–486 hits,
  integrity 0.65 at 3 min, 0.45 at 5 min, 0.00–0.17 at 10 min, sunk on 2 of 4 seeds
  (522, 588 s). Dive test: stock 5–10 hits before she is under, the hull 0.85–0.94 (was
  1.00); OAE 153–157, every boat lost after the dive; GWX one seed afloat. Comparing `AP`
  with the level alone (no factor, tried first): stock 0.02–0.33 at 10 min and one seed
  sunk after the dive, OAE sunk at 191–218 s.
- With the observed aim and hit rules on top (a silhouette point per volley;
  tower and casing hits spare the hull): stock 89–90 rounds, 22–28 hits, integrity
  0.69–0.81 / 0.44–0.70 / **0.31–0.51** at 3 / 5 / 10 min, afloat, level; OAE sunk at
  106–121 s on every seed; GWX sunk at 240–302 s on every seed. Most hull loss now comes
  from rounds at and under the waterline (the vertical error σ ≈ 1.4 m at 900 m spills
  many aim points on the 1.3 m hull strip into the water: leaks, a *guess* to revisit).
  The checks fail on the stock 0.75 bar and the OAE 210 s / GWX 300 s floors.
- With the zones' flooding rule for waterline hits (Hits above) and the
  casing sparing the compartments: stock 89–90 rounds, 15–22 hits, **no leak on any
  seed**, integrity 0.71–0.86 / 0.50–0.77 / 0.40–0.65 at 3 / 5 / 10 min (all hull wear;
  below the 0.75 bar); OAE sunk at 106–122 s on every seed (one 5-inch hit at the
  waterline holes up to half a compartment: 0.1 × charge against 1000 points, past the
  0.01 `Critic Flotation`); GWX sunk at 266–354 s on every seed (below the 300 s floor on
  two). Dive test passes on every set; Dover (stock, 2 min) 2 hits, hull 0.861.
- With the hole made by the hit's own compartment damage (effect on the `HitPoints`
  scale, no extra factor) and casing hits no longer wearing a boat's hull points (they
  did, through the ships' structure branch): stock 89–90 rounds, 15–22 hits, no leak,
  integrity 0.94–1.00 / 0.94–0.96 / 0.88–0.96 at 3 / 5 / 10 min; OAE 937–1354 rounds,
  184–272 hits, first leak 22–51 s, sunk at 276–495 s on three seeds, afloat at ten
  minutes on one (0.22 integrity, 0.78 flooded); GWX 1696–1763 rounds, 273–324 hits,
  leaks from 52–184 s but never past the flooding mark, afloat on every seed (0.28–0.35
  integrity). All checks pass. Hits at the waterline are a minority (an OAE trace over
  four seeds: 33 of 234 hits, 1 in 7, land 0.2 m up or lower), but each holes a
  400-point compartment by up to about 0.6, so a pack boat floods only after several.
- Current rules (the AI surface guns' ranging, the 0.8 m waterline band, casing hits
  reaching the deck gun and the rooms' gear but not the tower's): stock 89–90 rounds,
  8–14 hits, first damage 73 / 232 / 166 / 141 s, integrity 1.00 at 2 min on every seed,
  1.00 / 0.98 / 0.91 / 0.90 at 5 min, 1.00 / 0.90 / 0.82 / 0.84 at 10 min, no leak, afloat
  and level; the items reported are mostly the rooms' gear (fuel tank, batteries, diesels,
  pumps, tubes, radio, radar, hydrophone) and the compartments themselves, the tower's
  gear (periscopes, aerials, flak) from tower hits only (seed 1: five of six). OAE
  1010–1260 rounds, 218–254 hits, first hit 17–19 s (its 20 mm range at once), sunk at
  346–404 s on three seeds, afloat at 0.33 on one; GWX 1696–1763 rounds, 255–308 hits,
  first hit 28–43 s, integrity 0.30–0.41 at 10 min, afloat. Dive test: stock 0–1 hits
  before she is under, hull 1.00; OAE one seed lost; GWX none. All checks pass.

Escort rates of fire (`real_gunfire_escort_rates`: every escort class, cfg `UnitType` 3–4,
its 1942-06 fit, stopped broadside 900 m from the stopped, surfaced boat, 120 s; every
mount stays within its data's ceiling, fires at least the full loads the slowest (green)
crew would fire between its first and last round, and props fire nothing).
`real_gunfire_open_fire_distances` checks each set's `Sim.cfg` triples and that a
destroyer's light flak fires 300 m inside `[AI AA guns] Max fire range` and not 400 m beyond
it while the main guns fire at both (stock also at 1.5 km: main guns only).

With the observed crew table (default veteran crews, pause up to 0.4 of `Max fire
wait`): per mount stock 4.7-inch singles 11–12 rounds a minute, 4-inch twins 16–18; OAE
4-inch twins 21–25, 4.7-inch twins 17.5, 5-inch singles 6; 20 mm stock 75–248, OAE 243–365,
GWX 143–235; 2-pdr quadruples 107–224; 40 mm twins 61–124. Whole ships: stock 185–1077
rounds a minute (8.7 rounds/s, up to 48 in one second); OAE 18–1151 (6.7, up to 37); GWX
5–1802 (7.0, up to 66). `real_gunfire_open_fire_distances` with the boat stopped: stock and
OAE escorts see her and fire as at 6 kn (fewer rounds); the GWX destroyer does not see a
stopped boat at 3.2 or 3.9 km and fires nothing (ships fire only at what their lookouts
hold).

With the first reading of the rate model (default crews): stock 4.7-inch singles 9–11 rounds a
minute, 4-inch twins 13–15; OAE 4-inch twins 20–22, 4.7-inch twins 16–18, 5-inch singles
(Type 34) 5; GWX alike. Light flak fell most: 20 mm stock 68–194, OAE 147–313 (GE
quadruples), GWX 127–206; 2-pdr quadruples 82–207; 40 mm twins 50–110. Whole ships: stock
154–937 rounds a minute (7.5 rounds/s on average, up to 48 in one second); OAE 15–1015 (6.0
rounds/s, up to 36); GWX 4–1545 (6.0 rounds/s, up to 65). Before the rate model (the pause
drawn up to `Max fire wait` including the reload, no volley cap), per mount, rounds a minute: stock 4.7-inch singles 8–9 (data 3 s a round), 4-inch
twins 13–15; OAE 4-inch twins (Hunt, `4inMk19`: clip 2, 1 s + 2 s) 21–23, 4.7-inch twins
19, 5-inch singles (Type 34, 10 s) 6.5; light flak 20 mm 260–330, 2-pdr quadruple 320, 40 mm
twins 90. Whole ships: stock 257–1188 rounds a minute (16 classes, 10 rounds/s on average,
up to 60 in one second); OAE 20–1475 (23 classes, 8.4 rounds/s, up to 51); GWX 5–2149 (31
classes, 7.8 rounds/s, up to 90, the GWX Fletcher's seven 20 mm). Before the props fix the
same, plus the OAE and GWX props firing (2 rounds in 120 s per range finder).

To measure in the original: rate of fire of the deck gun and flak with a normal crew, hit
rates by range and sea state, how many hits sink a merchant, damage of shell hits to the
boat, the time gun crews need before a dive.
