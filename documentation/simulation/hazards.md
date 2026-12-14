# Hazards and aftermath

## Hazards and aftermath

Module `hazards` (`src/crates/opensh-sim/src/hazards/`: `field` minefields and nets, `survivors`,
`save`), run after collisions. What the original does: observed account
(`notes/observed/combat/hazards.md`): minefields guard harbour approaches and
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
  waypoints, the waypoint `Radius` in km its width there), `Density` (percent of squares
  holding a mine, *Likely*), the depth band `HeightIntervalMin/Max`, a net's `Height` (its
  top) and the window it is in place (`from` .. `until`, simulation seconds;
  `Field::active_at`). A field with no
  line (or no density) is dropped: 2 stock, 2 OAE, 8 GWX of 124 / 503 / 580
  (`notes/formats/mis/README.md`).
- *Mines* are not stored: `mines_near(state, c, radius)` draws them for the field's squares
  along each segment (side = the minefield object's `SquareLength`, *data*: 20 m in all
  sets, `MineFieldDummy.dat`: squares that fill with mines): a square
  holds a mine with the chance `Density`/100 (over 100: one more for the whole part), at a
  random place in it and a random depth in the band (on the floor where that is shallower),
  all from a hash of the scenario seed, field and square. The same mine therefore comes back
  at the same place every time. A stock harbour field (75, 0.3 km wide) has about 560 mines a
  km of length.
- *Dates*: a campaign field's layer window (`GameEntryDate`/`GameExitDate`, *data*) is
  turned into simulation time from the patrol's clock at its start: a field laid during the
  patrol acts and is drawn from its entry date on, one cleared stops at its exit date
  (`Field::active_at`, read by the mines, the nets and the view). Mission fields have no
  window (the mission's own date filters them). Saved with the field.
- *Contact*: moored contact mines only, in every set. A submarine or surface
  ship whose hull box (keel to tower top or the ship's top, length × beam; a ship's keel at
  its `Draft`, *data*) comes within the mine's body radius (from `NavalMine.dat`, 1.91 m)
  of a live mine of a field whose observer is hostile to it sets it off: `MineDetonated { unit, position }` and an `Explosion` at the mine. Its damage is the
  mine's own record (*data*: `NavalMine.zon` `Explossive` `AmmoDamageInfo`, stock and GWX
  effect 200–320, full-damage radius 2 m, outer 40 m; OAE 150–200, 10 m, 40 m; observed
  play agrees), the effect rolled in its range and applied by `damage` exactly as a depth
  charge's record (`boat_depth_charge_damage`: full within `MinRadius`, falling to the
  hull-damage edge; ships `ship_depth_charge_effect` out to `MaxRadius`). The mine is
  remembered as gone (`detonated()`); this tick's blasts are `blasts()`. Own fields do
  nothing. A boat is threatened by any field not of its side (an unknown owner's too); a
  ship only by a field of a known other side (`FieldOwner::threatens_ship`, *guess*: a
  side's shipping keeps to the swept channels and opened gates of its and its friends'
  fields, and the data's harbour traffic is not held at nets of unknown observer). The
  owner is the data's: the OAE fields that sank boats leaving Brest in the soak (`Minefield#23`
  from January 1942 and `#26` from May 1943: a 5 km wide arc about 100 km west of Brest from
  49.05N to 47.17N, density 10 / 15, mines 4–15 m deep) are `Side=1`, `Origin=British`, so
  Allied and live for Axis boats (test `real_hazards_brest_fields_by_owner`); the German
  fields of the harbour approach (`Side=2`) leave Axis boats alone. Read as above, crossing
  that arc surfaced meets about three mines (a 10 m swath through 5 km: 125 squares, 10 %
  mined, a quarter of the band within the surfaced keel's reach); a boat with its tower top
  below 17 m passes under. No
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
  a patrol), so a hull is not tested against each. Each tick the fields' bounds are taken
  once and the broad phase (`crate::broad::SweepIndex` over the hulls' centres) pairs each
  field with the hulls within the largest hull's reach of its bounds; mines and nets then
  test only those fields, in field order, with the exact tests above (after a net has
  pushed a hull, every later field). `SimState::set_brute_force_pairs` pairs every hull
  with every field: test `the_fields_near_each_hull_are_those_a_test_of_every_field_finds`
  compares the two tick by tick. Hazards in the OAE soak's harbour hour (84 units): 0.14–0.20
  → 0.03 ms a tick (`documentation/simulation/core.md`, "Performance").
- *Survivors* (`survivors()`; `hazards::data`): only when the data has the lifeboat models
  (`HazardConfig::survivors`, OAE and GWX; stock has none, observed). A ship that sinks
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
- *Rescue* (`survivors::rescue`, once a second; *ours*: neither the data nor the packs'
  documents have a rescue, and the packs' documents say the player's boat cannot help
  survivors): a living surface ship of the sunk ship's side, at most `RESCUE_SPEED` (4 m/s),
  whose hull box comes within `RESCUE_REACH` (15 m) of a lifeboat takes it aboard: the boat
  goes, and per rescuer and sunk ship `SurvivorsRescued { rescuer, ship, position,
  lifeboats }`. Ships do not steer for survivors (a convoy's slow ships take what lies in
  their track); submarines take nobody. No effect on the player (no report: the data has no
  line).
- *Men in the water* are not the simulation's: in the packs' data the debris pieces put
  them out where they land (`debris.dat` `Over_Water_NN` nodes creating `Dummy_Survivor` /
  `Dummy_Survivor2`), and the debris is drawn on the render side, so the game draws each man
  beside the landed piece that links him (`opensh_app::sinking::debris_swimmers`,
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
- *Config*: `HazardConfig::load(vfs)` (`equip` in the mission loader) measures the mine and
  the net panel, reads the mine's damage record, the square side, the ships' lifeboat
  groups and the rafts' drift; stock values without the files.
- *Visible under water*: `visible_under_water(vfs, file, node)` reads a node's (or its
  nearest descendant's) `VisibleUnderWater` `Under` flag for the renderer (mine and net:
  true).
- *Saves*: section `hazards` (fields, set-off mines, net contacts, survivors, launched ships;
  the config is rebuilt).
- *Reports*: the mine and net reports (`opensh_gamesound::speech`) are text only: no set's speech
  files have a mine or net line (searched).
- *Not done*: the lifeboat crew files seat men on the rafts, so the rowing boat is drawn
  empty.
- *Steering round*: AI ships and boats keep clear of the nets and minefields that would
  hold or mine them (collision avoidance, `simulation/ai.md`, "Collision avoidance").

Tests: unit (`hazards/tests.rs`, `field.rs`): a dense field sets off mines and damages the
boat; own fields and mines out of the depth band do nothing; a submerged boat into a net is
held between 60 and 70 m with one `NetContact` and damage, a surfaced one passes, one at
60 m passes under; a sinking puts out its 4 lifeboats and 6 men, the boats gone after their 2 h; none
without the models; the view lists mines and 12 net panels; save round trip; the cell
generator is deterministic, fills half the squares at density 50 and lifts mines onto a
shallow floor; a ship without a lifeboat group puts out only men; lifeboats drift 13-23 m in
5 min, men stay; a stopped Allied ship 30 m to starboard of an Allied wreck takes the two boats
on that side aboard (one `SurvivorsRescued`), an Axis ship to port none; with a 10 m/s wind
the boats are set 30 m to leeward in 100 s; a ship in an unknown owner's field sets nothing off, in an Axis field laid
at 60 s nothing before then and a mine after. Real data (`tests/real_hazards.rs`, three sets): the models measure as
above in all sets; mine records stock / GWX 200-320, 2 / 40 m, OAE 150-200, 10 / 40 m,
square 20 m, mine and net visible under water; 46 OAE and 91 GWX ship models with 2-10
lifeboats, rafts 326 m / 7200 s (GWX second 540 m); every ordnance unit reads (counts in
`notes/formats/mis/README.md`); the slice boat at 3 m/s and 28 m keel into a field of density 75
sets off a mine after 218-224 s: integrity stock 0.19, OAE 0.61, GWX 0.58; running on
at 28 m without orders, three minutes later stock and GWX are lost (after a second mine) and
OAE (0.22, two mines) is sinking past 83 m; into a net it is held 466 m north, speed 0, integrity 0.96-0.98; a sunk
merchant (`NKLS_`) puts out 4 lifeboats in OAE and GWX, none in stock; a stopped ship of its
class and side put beside the first takes 2 of them aboard within 5 s.

Point-blank survey (`real_hazards_point_blank_survey`: a mine hit is a
depth charge at point-blank range): each set's ship charge (170–230) and mine at the boat's
centre, surfaced and at 25 / 60 m, seeds 1–4, 20 min, with the zones' flooding rule, the
per-compartment spread and no depth factor; the damage-control team is manned before the
blast in every case (so surfaced and dived compare fairly). Holding the
depth after the hit loses the boat in every set and case (the damage water makes it heavy
and it sinks past the crush depth the damage has lowered). Hit dived, then surfacing at
standard speed: one mine or charge is survived in OAE and GWX (0/4 lost) and in stock 0–1/4
for a charge, 2–3/4 for a mine (stock rerun with the mid-compartment spread, the 0.85 share,
compartments of R / 2 and the crush-depth floor; the OAE and GWX figures predate them); two (2 min apart) lose OAE on 0–3 of 4, GWX on 1–4, stock
always. Hit on the surface: OAE 0/4 lost to one or two; GWX 4/4 to one mine or one charge;
stock 3/4 to a mine, 0/4 to a charge. The team on the surface is 3 men in GWX and 4 in stock
against 8 in OAE (and 8 dived in every set; why the surfaced crew gives fewer men is not yet
checked), and that, more than the blast, is why surfaced GWX and stock boats fare worse than dived ones here. Not yet
as observed: GWX should usually be lost to one mine even when surfacing, and a boat hit
on the surface should fare better than one hit dived.
