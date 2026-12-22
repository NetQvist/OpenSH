# Game: depths, sea floor, hazards

## Depths

The simulation's body position is the boat's reference point, at sea level when surfaced;
depth orders and the depth gauge use keel depth (`simulation/depth/datum-and-buoyancy.md`, physics). The game takes
them from the snapshot's `PlayerView`: `keel_depth` for the gauge, the dump and the order
echoes, `depths.periscope` for the periscope-depth order (11 m when the class gives none,
`opensh_sim::orders::periscope_depth`); the optic camera stands at the head of the periscope looked
through, from the model and the simulation (`session::periscope_camera_height`, "Cameras").

## Sea floor

`seabed` (`src/crates/opensh/src/seabed.rs`): `WorldSeabed` answers the simulation's
`SeabedSource` from the world relief, exactly as the drawn terrain is shaped
(`opensh_world::tiles::height_at` through `opensh_app::harbour::TerrainGround`, own 16-cell
cache behind a mutex): depth = − terrain height at world `origin + p` (the mission frame's
origin, `SimState::mission_origin`). So the floor the boat touches is the floor the player
sees; at a coast the tiles' waterline rule gives at least 16 m of water 100 m out where the 200 m
mask says sea; the deep ocean (relief byte 0) is 1,500 m. `seabed::install(state, land)`
is called in `Game::new` before the simulation thread starts and in headless runs before
the session starts (nothing without land data: `--no-land` keeps the deep ocean). Cells decode on the
simulation thread on first use (0.1-0.5 ms each); the simulation queries only every few
metres of travel (`simulation/sea-floor.md`, "Sea floor").

Messages and sound: a damaging `SeabedContact` of the player's boat brings "We're taking
damage, sir!" and its `Damaged` event "Hull damaged, sir!", the damaged compartments' and
systems' lines and the damage sounds as for collisions, (there is no "shallow waters" line). A boat driven
on aground pounds and reports new damage every few seconds; stopped, she lies quiet. Inside
the boat the hull creaks (creak level 2 for a gentle touch, 4 for a damaging one;
`audio.rs`). The navigator reports "Depth under keel is N meters" (`Report::DepthUnderKeel`,
string 4705, voice `Depth_under_keel_is`; the navigator has no digit lines, so the number is
text only), from 1000 m on that it is deeper than 1000 meters (4706; the sounder finds no bottom,
*reference*), when asked with the echo sounder's ping (`game/sound.md`, "Interface sounds"; a navigator officer order with "keel" in its name) and once when
less than 20 m of water is under a submerged boat's keel (*our threshold*; again after more
than 30 m).

Real data (`tests/it/real_seabed.rs`): floor depths stock / OAE / GWX at Dogger Bank
31 / 24 / 31 m, central North Sea 76 / 56 / 76 m, western Channel 80 / 52 / 80 m, the open
Atlantic and the Biscay abyssal plain 1500 m (byte 0), the Paris basin −38 m (land); about
0.1-0.5 ms for a query in a new cell, 0.1 µs after. Single missions with the floor installed, first minute: stock 20 missions,
322 ships and boats, 0 start below the floor, 0 contacts; OAE 7 / 134 / 0 / 0; GWX 153 /
2758 / 0 / 0. Player boats start with about 1490 m median water under the
keel (minimum stock 7 m, OAE 69 m, GWX 0 m). The academy navigation course (stock) starts
over 17 m of water, 12.3 m under the keel (`real_seabed_academy_navigation_start`; `world.md` Heights).

## Quays and piers

`quays` (`src/crates/opensh/src/quays.rs`): `Quays` answers the simulation's
`collision::statics::StaticSource` (`simulation/collisions.md`, "Quays and piers") with
the walls of the harbours' placed library pieces, exactly as they are drawn
(`opensh_app::harbour::HarbourKit`, built geometry only, `HarbourKit::geometry_only`):
- *Which pieces*: the harbours (`Locations.cfg` entries with `OnLand=false` and a placement
  file); of their pieces only the meshes reaching below the sea (their lowest point under
  sea level): quays, piers, moles, pens, piles. Houses and cranes on the land or on a quay
  cannot meet a hull; the settlement blocks (`OnLand=true`) stand on the terrain at or
  above `MinBuildingTerrainHeight` and are left out.
- *Walls*: each such mesh is cut by horizontal planes every 1 m (`LEVEL_STEP`) from −30 m
  (`LOWEST`) to +20 m (`HIGHEST`) *(ours)*; every triangle that does not lie flat (normal
  |y| ≤ 0.9, `FLAT`) gives a segment at each level it spans, facing the way the mesh's own
  normals say. A face whose front (0.25 m out, `FRONT`) lies inside another mesh at the same
  level faces no water and is dropped (two quay blocks side by side, a pier joining a
  quay; the ray test of "inside" looks only at the other mesh's segments in its 2 m band,
  `BAND`). One face's pieces at a level are joined end to end (ends within 1 cm,
  `JOIN_TOL`, found through a grid of such cells), and its segments at consecutive levels
  with the same ends make one wall from half a step under the lowest to half a step over
  the highest, within the mesh's height. Kiel: stock 3778 walls (0.25 s to build), GWX
  10249 (1.1–1.7 s); Lorient: stock 4908 (0.12 s), OAE 186408 from 4 million segments
  (3.3 s); Brest: stock 3714 (0.2 s), OAE 368724 from 9 million segments (about 50 s, nearly
  all of it the "inside" test); a quay block stands from −30.5 m to 6.4 m.
- *When*: a harbour is asked of the `quays` builder thread once a hull comes within 20 km
  of its anchor (`PREPARE`) and kept; a hull within 10 km (`REACH`, *ours*: the largest
  placement file reaches about 7 km) waits for it, so the walls never depend on how fast
  they were built (deterministic). `install` builds those near the player's boat at once.
  Walls are sorted into 50 m cells for the queries; the collisions ask for a hull's walls
  with 25 m to spare and take them out of that answer until she leaves it
  (`simulation/collisions.md`, "Quays and piers"). `seabed::install` installs it with the
  sea floor (nothing without land data or with `--no-land`).

Headless stills (`tools/local/game/look/piercollide/`, local only): the VIIC backed at half
astern from 45 m into a Kiel quay face (`--campaign --at` the spot `real_quays` prints,
`--script "t=0:telegraph half-astern" --seconds 24`), stock and GWX: before, her stern 15 m
inside the quay at 4 kn with no damage; now stopped at the face, "Stern Torpedo damaged",
"Rudder damaged", "Hull damaged" (integrity 0.93 stock, 0.97 GWX).

Real data: `tests/it/real_quays.rs` (`simulation/collisions.md`, "Quays and piers").

## Hazards

`hazards` (`src/crates/opensh/src/hazards.rs`; the rules in `simulation/hazards.md`, "Hazards and
aftermath"). A campaign patrol adds the campaign layers' minefields and nets in place at its
start or later, each with its layer window in simulation time, so fields laid or cleared
during the patrol come and go on their dates (`add_campaign_fields`, `campaign.rs`); a
mission's own come with the mission loader.

- *Models* (`HazardModels`, loaded the first time the snapshot's `HazardView` lists
  anything): the mine `NavalMine` and the net panel `Col_AntiSubNet` from the library (all
  sets), the rafts `Dmy_Raft01/02` and the rowing boat `Dummy_Rowboat`, the lifeboat crews (`LifeBoat1_crew.dat`, GWX also
  `LifeBoat2_crew.dat`, the whole file) and the men in the water `Dummy_Survivor/2`
  (OAE, GWX). A missing model is logged and left out.
- *Drawing* (`World::prepare_hazards`, `draw_hazards`, in the window and headless after the
  units): mines within 400 m of the boat with their chains, net panels within 3 km along
  each net's line, lifeboats with their crew and men in the water riding the waves (the
  sea's height at their point; a man's middle at the surface, *guess*); the men in the water
  of a sinking come with its debris pieces (`hazards::DebrisMen`, loaded with the debris;
  `rendering/sinking.md`, "Hazards and survivors"; they drift with their pieces). The crews'
  waving and weeping figures (`SitWave1`, `SitWave2`, `CryBaby1`) play their file's own
  morph loops (7-10 s) on game time while the view lists a lifeboat
  (`HazardModels::pose_morphs`, from `World::pose_morphs`; `rendering/animation.md`,
  "Vertex morphs"); every boat's crew of a file shares one pose. A lifeboat taken aboard by
  a passing ship (`simulation/hazards.md`, "Rescue") is no longer listed. A model whose data
  `VisibleUnderWater` flag is false is left out below the surface (the mine and the net
  are true: a mine is seen through the periscope or from the bridge in clear water, its
  only sign). Not yet in the event camera's second view.
- *Reports* (`opensh-gamesound`: `events.rs`, `speech.rs`; our wording, the data has none, text only: no set's
  speech files hold a mine or net line, searched): the
  weapons officer's "We've hit a mine, sir!" (`Report::MineHit`) and "We're caught in an
  anti-submarine net, sir!" (`NetCaught`), both alarms; the watch officer's "Survivors in
  the water, sir!" (`Survivors`) for a sinking the boat saw.
- *Sound and effects*: a mine goes off with the depth-charge explosion cue and its bursts
  under water (`sound_map.rs` in `opensh-gamesound`, `effects.rs` in `opensh-present`; the data has no mine sound); a net contact plays
  the data's `Collisions.AntiSubmarineNet_int` inside the boat, `_ext` outside. Each
  lifeboat within its sound's radius (30 m) plays the sound source of the lifeboat
  library's sound file (`LifeBoat&Debris.dsd`: the packs' lifeboat loop) at that file's
  `AmbientVolume` gain for where the ears are (the packs: none inside the hull, 0.95 under
  water); `audio::LIFEBOAT_SOUND`, silent inside, without the file.
- *Dump*: `--dump` writes `hazards mines_in_view=… net_panels_in_view=… survivors=…` when any.

Headless stills (scratch missions in a local mod layer: a net 250 m ahead, a dense
minefield, a merchant sunk by four torpedoes): the boat stopped against the drawn net with
"We're caught in an anti-submarine net, sir!" and flooding; moored mines with their chains
and the burst at the bow with "We've hit a mine, sir!" (the boat sank); OAE rafts with
their crews, men in the water, crates and barrels round the wreck, "Survivors in the water,
sir!" also seen through the binoculars.

Tests: `tests/it/real_hazards.rs` (three sets): the mine (3.81 m across) and the net panel
(87.39 × 37.84 m) load in all; OAE and GWX have both rafts, both men and 1 / 2 crew files;
stock has no lifeboats; each pack crew file has at least three morph loops longer than 1 s;
the packs' lifeboat sound is a looping table entry heard within
30 m and its file decodes (10.0 s OAE, 14.9 s GWX).
