# Rendering: gun mounts, fitted tower, radar aerials, control surfaces, torpedo-tube doors, torpedo launches, fittings, pennants

## Gun mounts

The deck guns and flak of the boats and the ships' guns train and elevate (game side,
`opensh/src/world/guns.rs`). The assembled
model's `Turret`s (`opensh-assets`, from the mounted gun's `wpn_Cannon`/`obj_Turret`) name
the training node and the elevating node with their limits and speeds; `GunRig::of` turns
them into the scene instances under each node and the nodes' rest transforms when the
model loads.

- **Laying** (`GunAims::update`, once per frame before the view): the gun the player looks
  from at F10/F11 (the one carrying the station's camera dummy) follows the view's bearing
  and elevation in wall time (also while paused); a mount the simulation has laid on a
  target (`CombatView::mount_targets`, every unit's mounts in mount order, matched to the
  model's turrets by gun name and order) trains on the target's bearing and elevates to
  the range table's elevation for its range, corrected for the mount's height over the
  target's waterline (`RangeTable::surface_elevation`, the simulation's lay), or along the
  line of sight at an aircraft;
  every other mount returns to rest. The bearing and range are the mount's own (its pivot
  in the hull, `GunRig::pivot`), not the ship's origin. A ship's mount draws what the
  simulation's mount does (`MountTarget::limits`, `opensh_sim::guns::limits::MountLimits`;
  `simulation/guns-limits.md`): the training keeps inside the data's arc, a sector
  through the bow (`min > max`, kept as the data writes it, `Turret::traverse`) included,
  is laid on bearings the data's firing windows and the shadow leave open, trains across
  a bearing only the windows close but never into one the shadow of the ship's own
  structure (ours) closes, goes the long way round when such a dead zone lies in the short
  way (`GunRig::slew_in`, `lay_for_in`, `MountLimits::trainable`), and an elevation the
  bearing does not allow is kept to the nearest it allows (the simulation lays there when
  the target's upper works are still in reach and holds the shot otherwise, so the
  barrels never point up while it fires flat). A mount with nothing closed uses the plain arc.
  All in simulation time at the data's `Traverse` /
  `Elevation` speeds (8.8 cm 10°/s, stock 2 cm 180°/s and 90°/s) inside the limits (a
  limited arc clamps to its nearer edge). The lay is worked out in the training node's
  frame, so a mount on a sloping deck (a few degrees of sheer) trains about its own tilted
  axis and still points where it is laid; the elevation limits are the mount's own.
  Stills (`--screenshot`) lay at once.
- **Drawing**: `World::draw_list` turns the instances under the training node by
  `pivot · R_y(−train) · pivot⁻¹` and those under the elevating node additionally by
  `pivot · R_x(elevation) · pivot⁻¹` (the per-node path of the propellers; nothing is added
  to `DrawInstance` or the frame). A ship broken in two keeps its guns at rest.
- **Recoil** (`recoil_at`, `GunRig::drawn_transforms`): from each round (`UnitView::gun_motions`) the
  elevating node's subtree stands back along its bore by `recoil_dist` m and returns linearly over
  `recoil_time` s (*data*; none without), drawn 2.5° higher × the share still to run (*reference*); a
  function of the shown time, drawn only (lay, muzzles and eyes stay); land sites' guns do not recoil.
- **Cameras**: `World::posed_station_eyes` moves the station eyes whose dummies hang under a
  moving node with it (the gun cameras are children of the gun's body, placed by the gun's
  `.cam` `EditObjPos`: `game/rendering.md`, "Cameras"), so the eye rides
  the gun as it trains and elevates; the view direction stays the station's rest bearing
  plus the look, level (surfaced bridge, deck gun and flak).
- **Muzzles**: each `Turret` carries its muzzles at rest (`Turret::muzzles`, model space),
  placed once the unit's equipment is in (a unit's own gun controller may sit on a mount
  point whose gun the `.eqp` mounts): through the `Fire.barrel` node (else the elevating
  node), at the far end of the elevating geometry along the elevating node's −z (a flash
  hider may hang beside the barrel node), one per `Fire.Muzzles` entry, moved across by the
  entry's `position` (metres in the barrel node's frame; an offset over 5 m is not taken; the
  widest turrets' outer barrels sit about 4 m off). An aircraft's gun dummy without geometry
  fires from its origin. A `Barrel` naming no node of the gun (a mod's renamed node) is read
  as the node carrying the `Fire.barrel` node (its cradle). `GunRig::muzzle` poses a muzzle
  and the bore with the mount's lay (shots take the barrels in turn, in the data's order);
  `world::guns::mount_rig` maps a simulation mount to its rig (the n-th mount of a gun name
  is the n-th rig of that name; the fitted boat's mounts come in position order on both
  sides, so each lands on its own position) and `World::muzzle` carries the muzzle by the
  unit's pose into the mission frame. The muzzle flashes and the drawn rounds start there
  (`rendering/gunfire.md`, "Game hook"); a simulation mount with no gun in the model (an
  `.eqp` entry whose mount point the model lacks) keeps the simulation's firing point.
  `real_muzzles_every_gun_fires_from_its_barrels` (`opensh` tests) sweeps every gun of every
  unit of the three sets and every fitted tower with each kit gun: laid over its arc and
  elevations, the bore and the barrel's own geometry (its long axis through the middles of
  its end sections) point where laid within a degree, every station eye on a gun sees its
  muzzle ahead within 30° of the view's centre, and every camera dummy a gun's `.cam` places
  stands there. A few pack ship guns' barrels are modelled up to about 2° off their node's axis
  (listed; the node lays them).
- **Land sites**: shore batteries and flak sites carry the same rigs
  (`rendering/land-sites.md`): their model is assembled as a unit's with the site's
  `Loadout`, `SiteModels` keeps its `GunRig`s, `GunAims::update` lays them on the boat the
  site fires at (`CombatView::site_mounts`: every site's guns in gun order with the site's
  target; matched to the rigs by gun name and order, `world::guns::site_rig`) from the
  site's pose (`world::guns::site_pose`: its ground position and heading, level), and
  `World::site_muzzle` gives the muzzle a `LandGunFired` flashes from. A destroyed site's
  guns stay as they were. `real_muzzles_every_land_gun_has_a_rig` sweeps every land class
  with each loadout at three dates on the three sets: every gun kind the simulation gives
  a site has a rig with muzzles (stock 7 kinds, OAE and GWX 17 each). GWX's Maunsell fort
  lists four 4.7-inch mounts on four mount points while its model has two of them: the
  third and fourth fire from the site's point (listed, as a ship's mount without a gun).

### Wrecked guns

A mount whose health is nil is shown as a wreck (wrecked guns are swapped for their library wreck model, the intact gun vanishes at once;
the wreck copies the gun's turn once, at the destruction).

- **Which mount**: `MountTarget::wrecked` (`mount_targets`) is `mount_health <= 0`: a ship's
  or aircraft's mount shot to pieces, a boat's station whose equipment is destroyed or not
  working (the deck gun's item is destructible, the flak items are not, so a flak gun shows
  its wreck once it is not working and whole again when repaired). Land sites' guns are not
  swapped (a destroyed site stops drawing its guns' motion only).
- **Which model** (assembly, `UnitOptions::wrecks`, on in the game's world and off for a
  model drawn on its own): when a library gun is mounted, `add_library_wreck` mounts a wreck
  beside it on the same mount point and records its root in `Turret::wreck`: the library
  root the gun's `ObjectRemains` controller names, looked up among all library files
  (`LibraryIndex::find`: the stock guns' `…01` /
  `…01_DM` copies, GWX ships' `…_destroyed`). The
  separate `Damage_*` library files are named by no controller and are not used. A gun
  without the controller, or whose name no library root carries, keeps its intact model. The wreck's camera dummies, crew graphs and clips are dropped (they would stand in
  for the intact gun's).
- **Drawing** (`world::guns::pose_wrecks`, after the gun lays): the wreck's instances are
  shrunk to a point while the mount is whole; once wrecked the intact gun (its root's whole
  subtree, base included) vanishes at once and the wreck stands in its place, turned
  by the training the gun had when it was destroyed (`GunAims` keeps that lay and the gone
  share per rig, `sunk_of`, 0 or 1; the wreck is a still model afterwards and does not turn
  on). The elevation goes only to named parts of the wreck; no wreck model has a part named by
  an `ObjectRemains` entry on a moving part (in any set), so only the turn is copied.
  A ship broken in two keeps its intact guns and hides the wrecks.
- **Without a wreck model** (`GunRig::drop_depth`, `fallen`): the
  intact gun drops through the deck by half its height (its subtree's bounds) falling from
  rest with gravity (9.81 m/s^2) up to 6 m/s, then vanishes; its lay is frozen
  from the destruction (`GunAims::fall` counts the seconds, simulation time; a still has it
  fallen already) and a repaired mount is whole again. A third case (a gun with
  collision spheres of its own in its `.zon`, thrown off as a loose piece) is not built:
  `opensh_assets::unit::gun_zones::collision_spheres` reads them and no library gun file of
  any set has one, so no gun takes it. Land sites' guns are not wrecked.

In a career the player's boat carries the conning tower and guns of its fit
(`campaign/careers/dockyard.md`, "Boat fit"); a single mission's boat carries her year's
default fit (`sensors::library::equip`), and a boat `Basic.cfg` does not know keeps the
class's dated `.eqp` entries. `BoatFit::model_links` (`opensh_sim::fit`) turns the fit into `.eqp`-style
entries: the tower's model on `Z01` (`[Z01]` of `Basic.cfg`: the `Dummy<k>` whose `Idx<k>`
is the `[CONING_TYPE]` index, `data/objects/Turm…_hd`; the XXI's `NULL`, its tower being
part of its hull) and, when the fit names guns, each position's mount (`M01`, `A01`,
`A02`, `S01`..`S03`, `guns::fitted::mount_name`) with `NULL` on the positions the fit
leaves empty (the flak tower VIIC/4 has no deck gun). `UnitOptions::fitted` applies them
after the dates and the loadout, so the fitted tower's own mount points take the fitted
guns. The same index table is used by all three sets. The `SNK` point follows the fit,
whatever the dates (`fit::snorkel_mount`): the snorkel when bought, else the casing's cover
(`NULL` without one), so the drawn snorkel is the one the simulation raises
(`simulation/depth/snorkel-mast.md`).

Game side (`opensh/src/world/fitted.rs`): `PlayerFit::of` reads the fit from
`SimState::fit` when the mission starts, and `World::set_player_fit` gives the player's
boat its own model slot (other boats of the class keep the class's equipment). Everything
taken from the model follows the tower: the gun rigs, the periscope and aerial masts, the
station cameras (bridge, UZO, flak; `StationEyes::of`) and the bridge crew's sockets.

**Tower emblem** (`UnitOptions::emblem`, `model::is_emblem_slot`): every tower of the three
sets carries a texture-less material `cfg#E01` (grey, on two quads, one each side, their
UVs spanning 0..1). With an emblem (the career's `BoatFit::emblem`, `PlayerFit::emblem`, part of the slot key; the museum's
boats the first flotilla's badge) the slot takes the picture, cut out by its alpha and
clamped; without one its faces are left out (every other boat). The packs' textured
`cfg#E02` front emblems keep their picture, cut out by its alpha (GWX's is fully
transparent). Stock's Type XXI, its tower part of the hull model, has no slot.

The boat's radar sets join the fit (in a single mission too, whenever the simulation fitted
a radar): the main set and OAE's fixed forward set beside a rotating one
(`RadarState::radar`, `front_radar`, `simulation/sensors.md`) hang on the tower's radar
mount points (`cfg#R0n_…`; the set's model is its root node in `Sensors.dat`, mounted like
any library equipment). The mount numbers differ between the sets (stock's front mount is
`R01`, GWX's `R02` on the same tower), so `PlayerFit::of` loads the boat's geometry with the
fitted tower once and places by position (`place_radars`, *our reading*): a fixed forward
set (not all round: GEMA) on the foremost mount within 0.3 m of the centre line (the
tower's front), a rotating or all-round set on a mount off it (the mast on the port side);
where the right kind is missing the main set takes any mount, the fixed forward one stays
off. Checked on the stock VIIC (GEMA on the tower front, 1943) and OAE's fourth VIIC tower (FuMO 61
on the port mast, GEMA in front).

## Radar aerials

`opensh_assets::aerials::radar_aerials` finds a model's turning aerials; the game turns them in the draw list
(`opensh/src/world/aerials.rs`, after the doors), each subtree with its node:

- **On the beam**: a set whose `Sensors.dat` `SensorData` is `Revolving` (OAE and GWX:
  FuMO 30, 61, 64, the `<fmo_ant>` node under the mounted set's root) turns about its node's
  up axis to the radar's relative beam (`UnitView::radar_aerial`, from
  `RadarState::aerial`: clockwise from the bow; `None` while the set is off or does not
  revolve, then it rests). Stock's sets and the fixed GEMA do not revolve and stay still.
- **On a loop**: a ship's node track that turns a full revolution in place (the angles
  between its keys add up to at least 1.9π, it ends within its widest key step of its start
  and the position keys stay within 1 cm; *our thresholds*) plays looped on a per-unit clock
  that runs while the unit is afloat (`PropellerPhases::aerial_time`).

## Control surfaces

Rudders and diving planes turn on the model with the simulation (game side,
`opensh/src/world/surfaces.rs`).
`opensh_assets::surfaces` finds each model's surfaces (the unit `.sim`'s `Rudders`,
`Front_diveplane` and `Rear_diveplane` node lists; a kind the `.sim` lists none of by node
name) and their hinges (`ControlSurface::{hinge, axis}`: model Y for a rudder, X for a
plane, through the node origin on the surface's forward half, else a quarter chord aft of
the leading edge). `SurfaceRig::of` takes each surface's node subtree with its instances.

- **Source**: `UnitView::rudder` (every ship and boat: the rudder's actual angle,
  `physics::Helm::rudder`, + = starboard), `UnitView::planes` (`[bow, stern]`, + = rise;
  `PhysicsState::planes`). The simulation already moves them at its rates, so the
  renderer does not smooth them. A surface whose system the damage model destroyed stays
  where the simulation holds it (the rudder stops with no rate; the planes as the dive
  model keeps them).
- **Pose**: `World::draw_list` turns the instances about the hinge, `hinge · R(axis, a) ·
  hinge⁻¹` (the per-node path of the propellers, `game/rendering.md`, guns and masts): a
  rudder at + swings its trailing edge to starboard, bow planes at + put their leading edge
  up, stern planes at + their trailing edge up. A ship broken in two keeps them at rest.
- **Checked**: headless stills of the stock VIIC and the OAE XXI at full port, centre and
  full starboard, seen from below against the surface (the trailing edges swing to
  starboard at a starboard rudder), a VIIC hard dive from the side (the dive model's
  −30° planes), and the stock XXI's bow from forward and above, surfaced (planes folded)
  and dived (out across the hull).
- **Folding planes**: a plane whose node the model turns about the vertical lies folded
  along the casing (only the XXI's bow planes, one node a side, 80°;
  `opensh_assets::PlaneFold`, hinge taken rigged out). It swings out about the vertical
  through its node origin by `UnitView::bow_planes_out` (0 folded ..= 1 out: the
  simulation rigs the bow planes out in 8 s for any dive, keeps them out dived and folds
  them once surfaced and level, `physics::dive::rig_bow_planes`), then turns with the
  planes; folded and level it is left as modelled (`SurfaceRig::pose`). The VII, IX and
  II bow planes are one fixed node across both sides with no fold in the data and do not
  fold. Boats without plane nodes (two midget boats, the XXIII, one coastal boat and one
  model with a rudder only) show none; two midget boats' rudder nodes have no geometry.

## Torpedo-tube doors

Each tube's outer shutter and cap open and shut on the model with the simulation (game side,
`opensh/src/world/doors.rs`).
`opensh_assets::doors::tube_doors` finds each tube's two door nodes (the unit `.sim`'s
`wpn_SubTorpedoSys.Tubes[]` names, in the simulation's tube order: on the VIIC `…Door01_FRU`
tube I starboard upper, `FLU` II port upper, `FRD` III starboard lower, `FLD` IV port lower,
`B` V stern, `R` starboard and `L` port; a model without that list orders its door nodes bow
first, upper before lower, starboard before port; the doors are numbered by side as the
simulation's tubes: the bow doors first, then the stern doors, each in the list's order) and their keyframe tracks
(`anim::node_tracks_from_scene`), the tube's mouth (the cap's middle) and axis (−Z bow, +Z
stern). `DoorRig::of` takes each door's node subtree with its scene instances.

- **Shading**: at load `shade_shutters_as_hull` gives each shutter vertex the normal of the
  hull's skin where it lies (the nearest hull vertex within 0.5 m facing within about 45°),
  so a shut shutter shades as part of the hull rather than as a flat plate.
- **Source**: `UnitView::tube_doors` (tube order, 0 shut .. 1 open; `weapons::Launcher::doors`).
  The simulation drives the whole sequence (`simulation/weapons/firing-and-runs.md`, "Tube doors"): a shot
  from a shut tube shows the door opening over 5 s, the launch when it is open, the door
  held 1.2 s and then shutting over 5 s; a tube opened in advance shows only the launch and
  the shutting. The renderer only poses the share it is given.
- **Pose**: the open share is a time on the door's clip (`TubeDoor::time_at`: open × the
  clip's 5 s), each leaf posed by its track relative to its first key
  (`DoorLeaf::transform`: `parent · L(t) · L(0)⁻¹ · parent⁻¹`), so the data's shutter swings
  first and the cap follows. Shut doors are drawn as modelled. A ship broken in two keeps
  them as modelled.
- **Checked**: `real_doors` (every tube of every boat of the three sets has both doors; the
  shut pose is the rest pose, the open pose differs); headless stills of the stock VIIC's
  bow beside and ahead, shut, open and a four-tube salvo open, and of the stern tube
  (`tools/local/game/doors/`, local). A shut door (share at or below
  `SHUT_BELOW`, 1e-4) is never posed: it is drawn exactly as modelled.

## Torpedo launches

A torpedo leaving its tube and running under water: the data's eject cloud at the tube
mouth, the torpedo coming out slightly upward, and its own bubble trail from the screws
(`opensh_render::launch`).

```rust
renderer.set_launches(Some(&LaunchFrame {
    launches: &[LaunchVisual { mouth, direction, age, velocity, speed, length, surface, seed, eject }],
    trails: &[TrailVisual { effect, now, start, first, count, surface, seed }],
    track: &[TrackPoint { ago, position }],
}));
```

- **Data** (`opensh_fxdata::torpedo_bubbles`, read with the weapon effects,
  `data_effects::WeaponEffects::torpedoes`): each boat's `wpn_SubTorpedoSys.eject_effect`
  (the same `@torpedo_eject` generator in every set) and each torpedo model's `…_trail`
  generator (stock: one for all; the packs: steam, the G7ut and electric differ), looked up
  by the shooter's model and the torpedo's class (`EffectsTracker::torpedo_bubbles`).
- **Game side** (`opensh/src/launch.rs`, the record in `opensh-present/src/launch.rs`):
  `record` keeps each `TorpedoFired` event (the effects tracker, for 9 s); `visuals` places
  each at its tube's mouth on the shooter's model (`World::tube_mouth`) in the render frame,
  along the tube's axis raised by `LAUNCH_RISE` (6°). The torpedo itself is drawn where the
  simulation has it (it starts in its tube and slides out over the eject time,
  `simulation/weapons/firing-and-runs.md`), with no launch timing of its own. For the trails it hands the
  renderer the screws' recent path of the nearest 16 running torpedoes within 600 m
  (`MAX_TRAILS`, `TRAIL_RANGE`): the drawn tail now, then a point every 0.1 s for 6 s
  (`TRAIL_STEP`, `TRAIL_SPAN`) from the effects tracker's position samples older than the
  shown time (`trail_samples`: the drawn pose is the newest point; the latest snapshot lies
  ahead of it, as the display clock runs behind), only where the screws are out of the
  tube's mouth.
- **Eject cloud**: the eject generator drawn through the data-effect path
  (`data_effect::emit`) from the mouth, turned so its forward axis (−z) runs along the tube,
  left behind as the boat moves, fading at the surface. Its six bitmaps (dense fine bubbles
  that grow and rise, short bright flashes, faint late specks) make the 2–3 m cloud at the
  mouth. A boat without the link keeps the procedural patch, burst and stream (every value
  *our fit*). The eject and trail bubbles have no forward scattering towards the sun (our
  look: the bubbles show no silver lining).
- **Trail**: each bitmap of the torpedo's trail generator emits at its rate (capped by its
  `MaxParticles` over its life) on a lattice of simulation time from when the screws left
  the tube, so the same moment gives the same bubbles. Each bubble starts where the screws
  were when it was born (the path above), rises at the data's speed read in m/s and the
  data's weight (a share of g, with its variation), spreads by 0.35 m per √s
  (`TRAIL_SPREAD`), and grows and fades by the data's curves; each is drawn as three
  sprites at a third of the opacity (`TRAIL_SPLIT`) for a grainy, lumpy stream. Steam
  trails in the packs live 4.5 s and are dense; electric ones are faint and short (life
  1 s). Bubbles fade at the surface.
- **Cost** (a salvo of four, two electric and two steam, from a dived VIIC, GWX, full
  density, release build): about 1 150 sprites 1 s after the shots (the four eject clouds),
  2 900 at 5 s (clouds and trails), 2 300 at 10 s (the trails); 0.4–0.7 ms of CPU a frame
  for all of them, no measurable change in the frame time (5–7 ms at 1200 × 900). Within
  the particle cap and scaled by the particle density. Not indoors.
- **Values**: the data's generators (sizes, speeds, curves, rates, colours, weights); the
  trail speed in m/s, the spread, the split, range, span and step are ours
  (`documentation/open-values.md`).
- The boats' own hull bubbles (single bubbles rising off the dived boat's casing) draw
  the same way: `propeller-wash.md`, "Hull bubbles".
- **Checked**: unit tests of the procedural launch, the trail (same input, same bytes; the
  bubbles behind the screws and rising; nothing before the screws leave) and the data
  lookups; stills from beside the bow and behind the torpedo
  (`tools/local/wake4/launch-before/`, `launch-after/`, local).

## Fittings

The packs' radio aerial, flag and crew on deck move on the player's boat, and the rooms'
hatches open, as the simulation has them (`simulation/fittings.md`); every other state-graph
node is a prop (`interiors.md`, "Props"): the rooms' props run by their own graphs; the
tower's UZO prop is found but not run on the exterior model. Stock has none.

- **Rigs** (`opensh_assets::fittings`): every model node carrying a state graph
  (`Model::graphs`, the nodes' `StateMachineCtl.GraphName`) whose name is a fitting's
  (`FittingPart::of_graph`: `DF_ANT` aerial, `SubFLG` flag, OAE `UCS_COD` and GWX
  `CREW_TYPE…` deck crew, `DD_Hatch` hatches, OAE `TROS`/`TRS_V`/`TRS_S` pennant line). The
  graph (`AssetCache::state_graph`, from `data/Library`) gives the clips by its shape
  (`GraphClips::of`): the up clip on the idle state's order branch, the loop held while up,
  the down clip on the way back. The clips bind by node name in the graph node's subtree.
  A fitting's clips key the nodes' local transforms in one frame (the down clip starts
  where the up clip ends), so the hold and down clips take the up clip's rest correction
  (`ClipBinding::adjust`; the up clip starts at the stored pose, the graph's idle state).
  OAE's deck crew are the unit file's placements (record type 11) of the crew library's
  figures under the deck-crew node, mounted at load (`unit::add_fitting_placements`; their
  bump maps are not taken as light maps, as the crew kit's).
- **Pose** (`FittingRig::locals`): up, the up clip from the change, then the loop (OAE's
  aerial turning); lowered, the down clip from the change, else the up clip backwards;
  stowed (lowered and the clip played out, and a fitting that never changed: the graphs
  start lowered), the down clip's last key, the data's lowered pose. That is the stored
  pose for the aerial, both packs' crew on deck, OAE's flag and the hatches; GWX's flag
  stows 5.79 m under it, OAE's pennant line 3–4 m. The time is the simulation's
  (`Fittings::since`), so the clips run with time compression and whatever the camera does.
  Game side `opensh/src/world/fittings.rs` moves the scene instances under each moved node,
  on top of what moved them already (masts); only the player's boat (`DrawOptions::fittings`).
- **Stowed, not drawn** (*ours*, `FittingRigs::hide_stowed`): the data stows the crew on
  deck and their ropes 2–3 m down inside the casing, the flag and its staff 5–6 m down
  inside the tower and the pennant line under the tower deck; a camera inside the hull
  would see them standing there. While stowed their parts are left out of the draw list
  (every unit with the rigs; another boat's fittings are always stowed); they are drawn
  throughout their up and down clips. The aerial (stowed in the tower top, flush or a few
  centimetres out) and the rooms' hatches stay drawn. Drawing only: the simulation's
  fitting state is not touched.
  The rooms: `InteriorState::hatches` (open, seconds since), posed in `InteriorPose::update`.
- **Times** (the packs' clips): OAE aerial up 7 s, turning ±90° on a 60 s loop, down 6.2 s;
  GWX up 2 s, 16 s loop, down 2 s; the flag held 2 s (GWX 5.5 s) then up 5.79 m at once,
  down at once; OAE's crew up at once, down after 4 s; GWX's crew at once; the hatches open
  in 2.5 s and shut in 1.5 s.
- **Checked**: `real_fittings_every_playable_boat` (every playable boat of the packs at two
  dates has the aerial, flag and deck crew with geometry that moves; the stowed pose is
  never above the stored one and equals it for the crew, the aerial, OAE's flag and the
  rooms' hatches; stock none; GWX's 1944 VII/IX towers have an aerial node without a mesh; both packs'
  VII and IX command rooms have hatches); `real_fittings_tower_crews` (OAE 10, GWX 17 tower
  figures play their clip, which fits their mesh and moves; stock none);
  `real_morph_deck_crew_plays` (every OAE deck figure waves on the order, drawn always or
  only now alike); the simulation's `real_fittings_graph_triggers_move_the_fittings`; OAE
  and GWX VIIC headless stills, aerial, flag, crew up and down (`--script "fitting ..."`).
- **Waving**: once up, the flag waves by its hold clip's vertex morph and OAE's deck crew
  play their own graphs (`CoD_…`: idle, pauses and waves) from the time they came up, fed
  the simulation's wave (`simulation/fittings.md`, "Waving": ahead slow or one third
  start it, hits, depth orders, guns, silent running and faster orders end it): the
  figures finish their clip and wave on until it ends, then idle again
  (`rendering/animation.md`, "Vertex morphs"). GWX's deck crew stand in their modelled
  pose (the data gives them no animation).
- **Tower gun crews**: the figures modelled into some towers (`<P_20mmGB_CT1>`, linked by
  the packs' AI boats' loadouts "Crew on Deck", "Uflak") play their gun's crew clip at the
  lay of the boat's gun of that type (`rendering/animation.md`, "Vertex morphs").

## Pennants

OAE's victory pennants: one per kill of the patrol, raised in base (game side
`opensh/src/world/pennants.rs`; models `opensh_assets::pennants`). They wave: each
pennant's own morph track (the flag library's mesh track) loops on game time through the
morph playback (`PennantModels::pose_morphs`, `rendering/animation.md`, "Vertex morphs").

- **Models**: OAE's flag library holds a pennant per kill type and tonnage
  (`cargo_<t>`, `tanker_<t>`, `troop_<t>`, `war_<t>`, the generic `…_Ship` and `war_Plane`;
  0.46 m long). A kill flies the pennant of its type (the class's `UnitType`: 101 tanker, 103
  troop transport, other merchants cargo, warships and submarines war, aircraft `war_Plane`)
  whose tonnage is nearest its own, else the type's generic one (*ours*).
- **Points**: the towers' twelve `cfg#F03_…`..`cfg#F14_…` points under the pennant line
  (`…_tros` / `<pen_tros>`, hung under the attack periscope), in number order (the `.eqp`'s
  twelve empty entries `F02`..`F13` match none: *our reading*). The XXI and the early VIIB
  tower have none.
- **Raising**: Ctrl+Shift+K (`Raise_pennants`, OAE's profile `[KEYS] Fixed`; *ours*: the
  pack's keyboard file binds Shift+K to the flak's target, and the line's graph raises on
  that order) toggles them, only docked at a home base on a
  career patrol (`BoardReader::docked`); they are taken in when the boat leaves. The line's
  clip holds 12 s, then swings the line up out of the tower; it flies from the attack
  periscope, so the pennants show with the periscope raised. The kills: the patrol board's
  `pennants` (the patrol tally; a save loaded mid-patrol takes the kind from the kill's kind
  until the class is looked up again). At most twelve.
- **Checked**: `real_fittings_pennants` (OAE: a pennant for every kind, each with an own
  morph that moves; every playable boat
  but the XXI and VIIB has twelve points, all under a pennant line that rises; stock and GWX
  no pennant models); a headless still of the OAE VIIC with twelve pennants and the
  periscope up (`--pennants cargo:6850,tanker:9490,... --script "periscope up"`).
