# Hazards and aftermath

## Hazards and aftermath

Module `hazards` (`src/crates/opensh-sim/src/hazards/`: `field` minefields and nets, `explosives`
explosive objects, `survivors`, `save`), run after collisions; its blasts' pass (`blast_triggers`)
runs after the escorts' tick. In play: minefields guard harbour approaches and
channels, touching a mine does heavy damage and often sinks the boat; nets block entrances at
depth, stop and damage the boat, the way past is the gap or over on the surface; a sinking
ship puts out lifeboats and men in the water that drift for a while, atmosphere only (the
boat cannot pick anyone up; our ships take lifeboats aboard in passing, below). Values:
`open-values.md` (Hazards).

- *Fields* (`HazardState::add_field`, `fields()`): the missions' `[OrdnanceUnit N]`
  (`add_mission_fields`, the mission loader) and the campaign layers' ordnance in place at
  the patrol's start or at any later time (`opensh::hazards::add_campaign_fields`,
  `add_field_window`) become `Field`s: kind (minefield
  `Type` 500 / net 501), owner (`Side`, else the roster's side of its `Origin`), the line of
  points (a net from the entity's `Long`/`Lat` through its waypoints; a minefield through its
  waypoints, the waypoint `Radius` in km its half width there), `Density` (mines per km²),
  the depth band `HeightIntervalMin/Max`, a net's `Height` (its
  top) and the window it is in place (`from` .. `until`, simulation seconds;
  `Field::active_at`). A field with no
  line (or no density) is dropped: 2 stock, 2 OAE, 8 GWX of 124 / 503 / 580.
- *Field shape and density* (*our reading*, untested): a minefield is the band a
  circle sweeps along its line, the waypoint `Radius` the circle's radius (km; the band is
  twice as wide), with round ends; a one-point field is a disc. `Density` is mines per km².
  Where two segments' circles overlap (at a waypoint) a mine is the earlier segment's
  only, so the density is not doubled.
- *Mines* are not stored: `mines_near(state, c, radius)` draws them for the field's squares
  along each segment (side = the minefield object's `SquareLength`, *data*: 20 m in all
  sets, `MineFieldDummy.dat`: squares that fill with mines): a square holds
  `Density` × side² / 1 km² mines on average (the whole part, and one more with the chance
  of the rest), each at a random place in it and a random depth in the band (on the floor
  where that is shallower), all from a hash of the scenario seed, field and square. The same
  mine therefore comes back at the same place every time. A stock harbour field (75, 0.3 km
  radius) has about 45 mines a km of length.
- *Dates*: a campaign field's layer window (`GameEntryDate`/`GameExitDate`, *data*) is
  turned into simulation time from the patrol's clock at its start: a field laid during the
  patrol acts and is drawn from its entry date on, one cleared stops at its exit date
  (`Field::active_at`, read by the mines, the nets and the view). Mission fields have no
  window (the mission's own date filters them). Saved with the field.
- *Contact*: moored contact mines only, in every set. A submarine or surface ship sets off
  a live mine when the mine's depth lies within the hull's height
  (keel to tower top or the ship's top; a ship's keel at its `Draft`, *data*) and its body
  comes within the mine's body radius (from `NavalMine.dat`, 1.91 m) of the hull's
  outline (length × beam) across: the swept width is the beam and the mine (OAE VIIC 5.3 +
  3.8 = 9.1 m), not a wider trigger radius, and a mine just below the keel stays. A finer touch would be the boat's or ship's `.zon` collision spheres
  (stock VIIC: 19 along the centre line, radii about 0.7–3.3 m, none for the tower) against
  the mine model's own surface; it would make contacts rarer and leave out the
  surfaced hits.
  Not built: the spheres are read (`opensh_assets::unit::gun_zones::collision_spheres`) but
  not yet placed in model space for hulls. **Everyone is hurt, only the field's dates matter** (a net still acts by side). The **depth band** is the range the
  mission states, `HeightIntervalMax` to `HeightIntervalMin` (*data*; a field set -15 to -4 m
  lies 4 to 15 m down, so a surfaced boat whose keel reaches 4 m meets its shallowest mines).
  A mine drawn deeper than the sea floor there is lifted onto the floor, its body radius above
  it, and stays live (*ours*). Collision avoidance keeps ships out of a field whose shallowest
  mines their keel reaches (`Field::depth_top`). **Blasts trigger mines too**
  (`blast_triggers`, after the escorts' tick): a depth charge within its `range`, a torpedo
  warhead or other explosion within the mine's full-damage radius, a shell hit or splash
  within a mine's body radius sets off the mines in reach; a mine's own blast sets off no other. Every mine that goes off **shoves ships**
  and boats within its outer radius away from it, by at most `SHOVE_MAX_M` (3 m, *guess*)
  falling to nothing at the radius. It sets off: `MineDetonated { unit, position }` and an `Explosion` at the mine. Its damage is the
  mine's own record (*data*: `NavalMine.zon` `Explossive` `AmmoDamageInfo`, stock and GWX
  effect 200–320, full-damage radius 2 m, outer 40 m; OAE 150–200, 10 m, 40 m), the effect rolled in its range and applied by `damage` exactly as a depth
  charge's record (`boat_depth_charge_damage`: full within `MinRadius`, falling to the
  hull-damage edge; ships `ship_depth_charge_effect` out to `MaxRadius`). The mine is
  remembered as gone (`detonated()`); this tick's blasts are `blasts()`. The
  owner is the data's: the OAE fields that sank boats leaving Brest in the soak (`Minefield#23`
  from January 1942 and `#26` from May 1943: a 5 km wide arc about 100 km west of Brest from
  49.05N to 47.17N, density 10 / 15, mines 4–15 m deep) are `Side=1`, `Origin=British`, so
  Allied (every boat is threatened now, so their owner no longer matters; test `real_hazards_brest_fields_by_owner`); the German
  fields of the harbour approach (`Side=2`) now act on Axis boats too. With the stated band (mines 4–15 m deep in `#23` and `#26`, 1–3 m
in `#36`) and the arc read as 10 km wide, an OAE VIIC crossing it straight can set off a mine
surfaced (`#23`, `#26`: the keel at 4.80 m reaches the shallowest 0.8 m of the band), meets the
most at periscope depth (the hull from 1.3 to 12 m, inside the band) and clears the band with
its keel at 30 m (the tower top at about 19.25 m); Brest's small `Minefield#36` is met surfaced
(9.1 m swept). The rates per crossing (*our fit*, test `real_hazards_brest_field_crossings`):
`#23` 0.07 surfaced, 0.69 at periscope depth, 0 at 30 m; `#26` 0.10, 0.94, 0; `#36` 0.09
surfaced. No
  detection: no report, no sound contact, not on the map; the crew learns of a
  mine when it goes off.
- *Nets*: the panels (87.4 m each, from `AntiSubNet.dat`) hang from the net's `Height`
  (+0.69 m) 37.15 m down or to the floor. A surfaced boat passes over. A submerged
  boat, or a surface ship whose keel reaches the net's top (the data's `Height`s are mostly 0 to
  −7 m, so small craft drawing less pass over, deeper hulls foul it), whose hull box
  overlaps the net's line and depth is pushed back to the side its centre is on and stopped
  while closing; once per contact `NetContact { unit, position, speed }`
  and, from 50 kJ, a contact hit of `NET_DAMAGE_SHARE` (10 %) of the collision rule's charge
  for that energy (`damage::collision_hit`; *guess*: no damage record for a net in any
  set). Under the net's bottom it passes; the gap between two nets is open water.
- *Cost*: the campaigns hold hundreds of fields (stock 122, OAE 450–470, GWX 520–540 in
  a patrol), so a hull is not tested against each, nor does a tick walk every field. The
  fields never change once added, so each field's bounds and the circle round them (its
  bounds' centre through their corners) are kept with the fields (`hazards::FieldCache`,
  rebuilt when a field is added or the fields are loaded; not saved), with an index of the
  circles' centres (`crate::broad::SweepIndex`). Each tick every hull at full detail
  looks up the fields in place whose circle it is within the largest hull's reach of (the
  circle holds every point within that reach of the bounds); mines and nets then
  test only those fields, in field order, with the exact tests above (after a net has
  pushed a hull, every later field). `SimState::set_brute_force_pairs` pairs every hull
  with every field: test `the_fields_near_each_hull_are_those_a_test_of_every_field_finds`
  compares the two tick by tick. Hazards in the packs' soak leaving Brest (about 80
  units): 0.11–0.22 → below 0.02 ms a tick under the bench lock (0.21–0.29 → 0.02–0.03
  ms on a loaded machine; `documentation/simulation/performance.md`, "Performance").
- *Explosive objects* (`hazards::explosives`, below).
- *Survivors* (`survivors()`; `hazards::data`): only when the data has the lifeboat models
  (`HazardConfig::survivors`, OAE and GWX; stock has none). A ship that sinks
  puts out the lifeboats its `.val` names (*data*: one `Lifeboat<size>` node creating a
  group of `Main_dummyLB.dat` with 1-5 slots of two boats, each of the three models
  `Dmy_Raft01`, `Dmy_Raft02`, `Dummy_Rowboat` (variants 0-2; the rowing boat drifts like
  the first raft when it has no mover): 2-10 boats; 46 OAE and 91 GWX
  ship models; other ships none; `HazardConfig::lifeboats_of`) beside its hull,
  alternating sides. A lifeboat moves straight away from the wreck at its raft's mover
  speed and is gone when the mover's track ends (*data*: 325 m in 7200 s, GWX's second raft
  540 m); the wind sets it to leeward at `LEEWAY` (3 % of the modelled sea's wind, *ours*:
  the debris' share, so the boats keep with the debris and its men); at most 96 at once.
  Event `SurvivorsLaunched { ship, position, lifeboats, seen }` (`seen`: the player holds
  the ship as a contact).
- *Count* (`survivor_tally()`, `tally_of(ship)`: `SurvivorTally { ship, launched, rescued,
  gone }`, `adrift()`): each sunk ship's lifeboats as they go: put out, taken aboard (below),
  gone at the end of their drift or past the 96. Ships without lifeboats are not listed.
- *Rescue* (`survivors::rescue`, once a second; *ours*: the data has none, and the
  player's boat cannot help survivors): a living surface ship of the sunk ship's side, at most `RESCUE_SPEED` (4 m/s),
  whose hull box comes within `RESCUE_REACH` (15 m) of a lifeboat takes it aboard: the boat
  goes, and per rescuer and sunk ship `SurvivorsRescued { rescuer, ship, position,
  lifeboats }`. Ships do not steer for survivors (a convoy's slow ships take what lies in
  their track): no set's data has a rescue (no rescue-ship class or role, no key in any cfg,
  `.val` or library file; GWX's air-sea rescue launch is a roster entry with no rescue data)
  so going out of the way for them would be
  ours alone. Submarines take nobody. No effect on the player (no report: the data has no
  line).
- *Men in the water* are not the simulation's: in the packs' data the debris pieces put
  them out where they land (`debris.dat` `Over_Water_NN` nodes creating `Dummy_Survivor` /
  `Dummy_Survivor2`), and the debris is drawn on the render side, so the game draws each man
  beside the landed piece that links him (`opensh_fxdata::sinking::debris_swimmers`,
  `documentation/rendering/sinking.md`, "Hazards and survivors"), drifting with it (3 % of
  the wind) until the waterlogged piece is gone. The data gives a man no mover and no
  animation (`FloatingObject` only), so he does not swim, and nobody picks him up.
  `SurvivorKind::Swimmer`
  remains for older saves (they float for 20 min, *guess*).
- *Aftermath*: a wreck rests on the floor (`damage`, "Sinking motion"; "Sea floor"); the oil
  slick and debris from `fire` stay; survivors as above.
- *View*: `Snapshot.hazards: HazardView { mines (within 400 m of the player), nets (panels
  within 3 km: position at the panel's root, heading along the line), survivors (kind,
  position, heading, variant) }`.
- *Config*: `HazardConfig::load(vfs)` (`equip` in the mission loader, through
  `HazardConfig::shared`: once per data set while held) measures the mine and
  the net panel, reads the mine's damage record, the square side, the ships' lifeboat
  groups and the rafts' drift; stock values without the files.
- *Visible under water*: `visible_under_water(vfs, file, node)` reads a node's (or its
  nearest descendant's) `VisibleUnderWater` `Under` flag for the renderer (mine and net:
  true).
- *Coming into play*: out of play (`detail`) no field is looked at, so a unit may come into
  play inside a minefield hostile to it; it passes that field's mines until it is clear of
  every such field (`hazards::enter_play`, `HazardState::passing`).
- *Saves*: section `hazards` (fields, set-off mines, net contacts, survivors, launched ships,
  the lifeboat count, the units passing a field (older saves: none), the keys of the explosive
  objects gone (older saves: none, every object stands); the config and the standing explosive
  objects are rebuilt (those gone are taken out again); a save without the count counts the boats
  afloat).
- *Reports*: the mine and net reports (`opensh_gamesound::speech`) are text only: no set's speech
  files have a mine or net line (searched).
- *The rowing boat has no crew*, as the data has it: the crew files are named for the two
  rafts' meshes (`LifeBoat1_crew` for `Dmy_Raft01`'s `LifeBoat1_01`, `LifeBoat2_crew` for
  `Dmy_Raft02`'s `LifeBoat2_02`), the rowing boat is a debris piece (`DD_Rowboat`, as
  `DD_Crate1` and `DD_Barrel`), and no file of either pack places a crew figure (their ids
  are in no other file). The game seats the crews on the rafts
  (`documentation/game/sea-floor-and-hazards.md`).
- *Steering round*: AI ships and boats keep clear of the nets and minefields that would
  hold or mine them (collision avoidance, `simulation/ai.md`, "Collision avoidance").

Tests: unit (`hazards/tests.rs`, `hazards/field/tests.rs`): a dense field sets off mines and damages the
boat; own fields and mines out of the depth band do nothing; a submerged boat into a net is
held between 60 and 70 m with one `NetContact` and damage, a surfaced one passes, one at
60 m passes under; a sinking puts out its 4 lifeboats and 6 men, the boats gone after their 2 h; none
without the models; the view lists mines and 12 net panels; save round trip; the cell
generator is deterministic, puts about 76 mines in a 1.5 km² field of density 50, lays every
mine of a field set -30 to -15 m between 15 and 30 m down and lifts mines onto a shallow floor; the same straight field with a middle waypoint has as many mines
as without (the overlapping circles counted once), both within 5 % of the density × area; a ship without a lifeboat group puts out only men; lifeboats drift 13-23 m in
5 min, men stay; a stopped Allied ship 30 m to starboard of an Allied wreck takes the two boats
on that side aboard (one `SurvivorsRescued`), an Axis ship to port none, and the count reads
4 put out, 2 aboard, 2 adrift, after a save too (a save without the count: 2 put out, 2
adrift), then 2 gone after the 2 h; with a 10 m/s wind
the boats are set 30 m to leeward in 100 s; a ship in an unknown owner's field sets nothing off, in an Axis field laid
at 60 s nothing before then and a mine after. Real data (`tests/it/real_hazards.rs`, three sets): the models measure as
above in all sets; mine records stock / GWX 200-320, 2 / 40 m, OAE 150-200, 10 / 40 m,
square 20 m, mine and net visible under water; 46 OAE and 91 GWX ship models with 2-10
lifeboats, rafts 326 m / 7200 s (GWX second 540 m); every ordnance unit reads; the slice boat at 3 m/s and 28 m keel into a field of density 1875 (as dense as the
data's 75 read as a share of squares)
sets off a mine after 215-217 s: integrity stock 0.30, OAE 0.61, GWX 0.65 (the hull
under the 6.5 fall-off and the 8.2 armour bar); running on at 28 m without orders, three
minutes later, after a second mine, stock is lost, OAE (0.24) and GWX (0.26) are at 23 m; into a net it is held 466 m north, speed 0, integrity 0.96-0.98; a sunk
merchant (`NKLS_`) puts out 4 lifeboats in OAE and GWX, none in stock; a stopped ship of its
class and side put beside the first takes 2 of them aboard within 5 s, counted (4 put out, 2
aboard, 2 adrift); stock counts nothing.

Point-blank survey (`real_hazards_slow_point_blank_survey`: a mine hit is a
depth charge at point-blank range): each set's ship charge (170–230) and mine at the boat's
centre, surfaced and at 25 / 60 m, seeds 1–4, 20 min, with the zones' flooding rule, the
per-compartment spread and no depth factor; the damage-control team is manned before the
blast in every case (so surfaced and dived compare fairly) and sent where it is needed most
(the extra `auto_repair_team`, on in the test). Holding the
depth after the hit loses the boat in every set and case (the damage water makes it heavy
and it sinks past the crush depth the damage has lowered). Hit dived, then surfacing at
standard speed: one mine or charge is survived in OAE and GWX (0/4 lost) and in stock 0–1/4
for a charge, 2–3/4 for a mine (stock rerun with the mid-compartment spread, the 0.85 share,
compartments of R / 2 and the crush-depth floor; the OAE and GWX figures predate them); two (2 min apart) lose OAE on 0–3 of 4, GWX on 1–4, stock
always. Hit on the surface: OAE 0/4 lost to one or two; GWX 4/4 to one mine or one charge;
stock 3/4 to a mine, 0/4 to a charge. The team on the surface is 3 men in GWX and 4 in stock
against 8 in OAE (and 8 dived in every set; why the surfaced crew gives fewer men is not yet
checked), and that, more than the blast, is why surfaced GWX and stock boats fare worse than dived ones here. Open:
GWX should usually be lost to one mine even when surfacing, and a boat hit
on the surface should fare better than one hit dived.

## Explosive objects

Module `hazards::explosives`. An object of the scene whose model carries the data's `Explossive`
record goes off once when it is struck, damages the ships and boats in its radius and is gone.

- *Which*: any object placed with `HazardState::add_explosive(Explosive)` under a stable key
  (`Explosive::from_model(vfs, model, key, name, position)`: the record from the model's damage
  file beside it, `explosive_record`, *data*: `AmmoDamageInfo` `MinEF`, `MaxEF`, `AP`,
  `MinRadius`, `MaxRadius`, `Explosion_Effect`, `Water_Effect`; the body radius from the
  geometry of the model's root node and the nodes below it, measured as the mine is for the
  minefields: the farthest horizontal (x or z) extent about the node's origin, the height left
  out and a node named for a cable (the library bomb's `GroundCable`) left out with its
  subtree, one helper for both). The data's records (test
  `real_hazards_explosive_objects_per_set`): stock has one, the mine (`NavalMine.zon`); OAE and
  GWX the mine, the aerial bomb's library model (`AerialBomb.zon`: the air stores, which go off
  by their own rule) and one air-folder class, the barrage balloon (a land-layer unit,
  `UnitType` 306, effect 200-320, 2 / 40 m). OpenSH places no balloons yet, so in play the mines
  are the only explosive objects, and they keep their own rules (above); the rule is built and
  tested for any object. Every record links the particle library's `@Depthcharge_explosion` and
  `@Depthcharge_deepwater`.
- *Struck* (*ours*: the data gives no trigger radius): a weapon going off within the object's
  body radius this tick (a shell's hit or burst in the air or on the water, a land gun's hit, a
  torpedo's, air torpedo's or bomb's hit, any other `Explosion` that is not another explosive's:
  a mine's or a ship's cargo going off), a depth charge within its `explosion_range` (*data*) of
  the body (as it sets off mines), a hull at full detail touching it (the mines' contact test: its centre within the
  hull's keel-to-top height and its body within reach of the hull's outline), or an aircraft
  whose position lies within its body.
- *Once*: the pass (`blast_triggers`, after the mines' blasts and before damage) first finds the
  objects struck, from the tick's events before it and where the hulls and aircraft are, then
  sets each off in key order: the object leaves the scene in the same pass, its key goes to
  `explosives_gone()`, and it is set off by key only while it stands, so it cannot go off
  twice, deal damage twice or be hit once gone.
- *Blast*: an `Explosion` at the object (strength on the torpedo scale, as a mine's) and a blast
  for the damage model (`blasts()`: the effect drawn between `MinEF` and `MaxEF` from the
  scenario seed, the object's key and the tick), applied by `damage` exactly as a mine's: a boat
  by the record's fall-off (whole within `MinRadius`, 1 / s² out to `MaxRadius`) against the
  hull's armour bar, a ship by the explosion fall-off out to `MaxRadius`; nothing past
  `MaxRadius`. `explosive_blasts()` lists the objects set off this tick with the effect to play:
  `Water_Effect` for an object at or below the sea's surface, `Explosion_Effect` above it; the
  same goes out as an `ExplosiveDetonated` event beside the `Explosion` (the key, the place, in
  the water or not, the effect's object id in the particle library). The presentation plays
  that effect where the object stood (`opensh_present::effects`, found among the registered
  particle-library effects by its id, `DataEffectSet::library_ids`; one not registered is
  logged and not shown); the object throws no debris of its own (*ours*).
- *No chains* (*ours*): an explosion never sets off another explosive. The strikes are read
  before any object of the pass goes off, and a mine's or a ship's cargo's blast is never one; the mines' pass runs
  first, so an object's blast sets off no mine either. An object inside another's blast, its
  centre even within the other's body, stands.
- *Saved*: the keys gone; the rebuild places the objects again and the load takes those gone
  out, and an object placed again under a key that went off is refused, so a detonated object
  stays gone. A save without the keys loads with every object standing.

Tests (`hazards/tests.rs`): one shell burst beside an object 10 m off a boat's bow gives one
`Explosion`, one `ExplosiveDetonated` and one blast (effect 200-320, the water effect under
water), damages that boat,
leaves a boat whose stern is `MaxRadius` + 1 m off untouched and removes the object; the same
shell again does nothing; the same scenario draws the same blast; of two objects 3 m apart
(the second's 4 m body holding the first's centre) the one struck goes off (the air effect
above the sea) and the other stands, then and later, and a mine's blast at its centre does not
set it off; a boat's bow touching an object sets it off and damages the boat, one 10 m off the
stern stands; a save keeps the object gone through the rebuild (refused if placed again) and a
save without the keys keeps both standing. Real data (`tests/it/real_hazards.rs`,
`real_hazards_explosive_objects_per_set`): the records per set as above, both effects in the
particle library, the mine's body 1.91 m in every set (its mesh, mooring cable included,
reaches 118 m down) and the balloon's 39.7 m (OAE) / 41.6 m (GWX): its model is one mesh,
cable and all, anchored at the origin with the balloon some 35 m off it and 100 m up, so the
measure about the origin is not yet the balloon's own body (open).
