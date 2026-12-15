# Game: depths, sea floor, hazards

## Depths

The simulation's body position is the boat's reference point, at sea level when surfaced;
depth orders and the depth gauge use keel depth (`simulation/depth.md`, physics). The game takes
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
sees; at a coast the tiles' waterline rule gives at least about 20 m of water 100 m out where the 200 m
mask says sea; the deep ocean (relief byte 0) is 1,000 m. `seabed::install(state, land)`
is called in `Game::new` before the simulation thread starts and in headless runs before
the session starts (nothing without land data: `--no-land` keeps the deep ocean). Cells decode on the
simulation thread on first use (0.1-0.5 ms each); the simulation queries only every few
metres of travel (`simulation/sea-floor.md`, "Sea floor").

Messages and sound: a damaging `SeabedContact` of the player's boat brings "We're taking
damage, sir!" and its `Damaged` event "Hull damaged, sir!", the damaged compartments' and
systems' lines and the damage sounds as for collisions, as recorded in the original
(`notes/observed/handling/sea-floor.md`; no "shallow waters" line there). A boat aground
pounds and reports new damage every few seconds. Inside
the boat the hull creaks (creak level 2 for a gentle touch, 4 for a damaging one;
`audio.rs`). The navigator reports "Depth under keel is N meters" (`Report::DepthUnderKeel`,
string 4705, voice `Depth_under_keel_is`; the navigator has no digit lines, so the number is
text only) when asked (a navigator officer order with "keel" in its name) and once when
less than 20 m of water is under a submerged boat's keel (*our threshold*; again after more
than 30 m).

Real data (`tests/it/real_seabed.rs`, with the sea fill): floor depths stock / OAE /
GWX at Dogger Bank 44 / 33 / 44 m, central North Sea 100 / 74 / 100 m, western Channel
105 / 69 / 105 m, the open Atlantic and the Biscay abyssal plain 1020 m (byte 0, the fill and
the shelf ramp), the Paris basin −38 m (land); about 0.1-0.5 ms for a query in a new cell,
0.1 µs after. Single missions with the floor installed, first minute: stock 20 missions,
322 ships and boats, 0 start below the floor, 0 contacts; OAE 7 / 134 / 0 / 0; GWX 153 /
2758 / 2 exempt / 0 contacts. Player boats start with about 1000 m median water under the
keel (minimum stock 7 m, OAE 85 m, GWX −2 m). The academy navigation course (stock) starts
over 20 m of water, 14.2 m under the keel (`real_seabed_academy_navigation_start`; the
original shows 10–20 m, `world.md` Heights).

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
