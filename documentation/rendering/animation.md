# Animation

Keyframe animation of model nodes from the data's controller tracks (`ExtAnimCtl`,
`MngExtAnim`). Code: `opensh-assets::anim`
(data model, sampling, binding, poses), `opensh-render::import::ModelInstances` (part →
instance map), `opensh-viewer/src/anim.rs` (playback). Frame conversion only in
`opensh-assets::frame`.

Status: **v1** — node transform clips play (gun traverse and elevation). Crew figures
(below) play their station's idle loop, including the body's vertex morph (decoded and baked).
Gun crews follow their gun's lay through `Driver::time_for`; the ships' gun crews follow
their gun's elevation through its crew manager (`MngExtAnim`). Meshes with their own morph
(flags, pennants, sails, harbour figures), the boat's raised flag and OAE's crew on deck
morph on the GPU ("Vertex morphs").

## Data model (`opensh_assets::anim`)

| Type | Meaning |
|------|---------|
| `Clip { name, source, tracks, morphs, unresolved }` | One `AnimationObject` of a `.anm` or `.dat` file. `duration()` = last key time over all tracks (keys start at 0 in all data). Immutable, shared as `Arc<Clip>`. |
| `NodeTrack { node, flags, position_flags, rotation_flags, pre, post, rest_translation, rest_rotation, positions, rotations }` | One driven node. Keys `Key<Vec3>` / `Key<Quat>` sorted by time (`f32` seconds as stored), already in the engine frame. `pre`/`post` are the pivot terms from the transform track; `flags` the transform track's flag byte as stored, `position_flags`/`rotation_flags` the key tracks' decoded flags (`TrackFlags`). |
| `TrackFlags { curve, from_current }`, `Curve::{Linear, Step, Bezier}` | The flag byte of a track's kind word (*data*, every track; the meanings *reference*): low bits the curve (0 linear, 1 step, 2 Bezier), bit 7 (`0x80`) "start from the current pose". |
| `MorphClipTrack { node, flags, keys, frame_count, vertex_count }` | Vertex-morph track of a clip; the crew decode it (`crew`), the fittings and deck crew through `morph` below. |
| `ScalarTrack { target, flags, keys }` | A kind-0 track: one value over time on a light node (`scalar_tracks_from_scene`; `value_at(t)` with the track's curve). |
| `ClipBinding { clip, root, targets, adjust, driver }` | A clip bound to a `Model`: per track the model node it drives (`None` if not found), a left correction that keeps the model's stored rest transform exact (identity where the pivot rule holds), and the `ExtAnimCtl` value range. |
| `Driver { min, max }` | `ExtAnimCtl` `MinValue..MaxValue`: `time_for(value, clip)` maps the controlling value (elevation, bearing) linearly onto the clip (Likely). |
| `ExtAnimManager { node, range, group, clips, links }`, `ExtAnimLink { node, clip, driver, sources }` | A gun's crew manager (`MngExtAnim` on the gun root, `Model::ext_managers`): its `MinValue..MaxValue` range, `AnimGroup`, `AnimList` (the clips it drives), and per crew dummy of the gun whose `ExtAnimCtl` names a listed clip the link: that dummy, the clip, the dummy's range and the files to look for the clip in. `clip_time` holds the elevation in the manager's range, then spreads it over the link's range onto the clip. |
| `Pose` | Local and model-space transforms of every model node: `new`/`reset` (rest), `apply(binding, t)`, `apply_from(binding, t, start)` (a clip that started with the model in pose `start`), `compose`, `world()`, `part_transforms(model)`. |
| `Wrap::{Loop, Clamp}` | What the caller does past the end; the tracks carry no loop flag. |

`Model` (in `opensh-assets::model`) now keeps the hierarchy: `nodes: Vec<ModelNode { name,
parent, local }>` (parents before children; roots' `local` is model space), `Part::node`,
`MountPoint::node`, and `animations: Vec<ClipBinding>`. Mounted equipment hangs on its mount
point's node (`ModelBuilder::mount_file/mount_node` take the mount point index), so it follows
an animated parent.

**Tracks on nodes** (no `AnimationObject`): `node_tracks_from_scene(scene, source)` returns a
`NodeTrack` per transform track whose target is a scene node (named after the node), with
its key tracks. The boats' torpedo-tube doors move this way; `opensh_assets::doors` builds
`TubeDoor { tube, stern, leaves, duration, mouth, axis }` with a `DoorLeaf { part, node,
parent, track }` per door (shutter, cap) and poses a leaf relative to its first key
(`DoorLeaf::transform(t)`), the game driving the time from the simulation's door share
(`documentation/rendering/moving-parts.md`, "Torpedo-tube doors").

## Sampling

- Each key track joins its keys by its flag byte's curve (the byte *data*, the meanings
  *reference*):
  - **linear** (0): positions straight, rotations spherical-linear on the short arc (glam
    `slerp`);
  - **step** (1): each key holds until the next;
  - **Bezier** (2): a cubic Hermite curve through the keys, the tangent at a key the
    difference of its neighbours over their time span, one-sided at the ends (*ours*: the
    data stores no tangents); with two keys the straight line. Rotations run on the
    quaternion components (turned to one hemisphere) and are renormalised.
  Before the first key the first value holds, after the last the last one; no keys → the
  transform track's rest value. In the data: bit 7 on the crew clips' tracks (stock 905 of
  999 position, rotation and transform tracks of the `.anm` files), Bezier on a few `.dat`
  tracks (stock 11 carry `0x0200`), the kind-0 light tracks among them.
- **Start from the current pose** (bit 7: the bit *data*, its meaning *reference*): when the
  clip starts, the track's key 0 is the pose its node is in then (`NodeTrack::local_from(t, start)`, `Pose::apply_from`), so
  the motion runs from wherever the node is to key 1 over the first key interval (typically
  0.04–0.16 s) with no jump. The start pose is turned into the track's own frame
  (`pre⁻¹ · local · post⁻¹`) first. `NodeTrack::start_span` / `Clip::start_span`: how long the
  start pose shapes the motion (the first key interval; Bezier: the second, whose tangent
  leans on key 0). Morph tracks carry the flag too (`Clip::morph_start_span`): the crew body
  runs from its current shape to the frame of key 1.
- Local transform of a driven node: `pre · T(position(t)) · R(rotation(t)) · post`
  (`NodeTrack::local_at`), in the engine frame. At the rest values this is the node's stored
  transform (stock 39/39).
- **Scalar tracks** (kind 0, `scalar_tracks_from_scene`): a value over time on a light node,
  all of the data's Bezier; `ScalarTrack::value_at`. Every one sits in a library file
  (`data/Library`: the lightning flashes' lights in all sets, a buoy light in OAE), none in
  the crew, room or unit files.
- `Clip::sample(t) -> Vec<Mat4>`: per track, the local transform at `t` seconds.
- Hierarchy: `Pose::compose` multiplies parent world × local in node order; parts read the world
  transform of their node.
- Time is `f64` seconds into the clip; sampling is a pure function of (clip, t), so results are
  reproducible. A simulation will turn its integer ticks into clip time.

## Loading and binding

- `AssetCache::clips(vfs, path)` decodes a file's clips once (`clips_from_scene`);
  `AssetCache::anm_clip(vfs, name)` finds a clip by name over all `.anm` files (index built on
  first use).
- While building a model, every node with an `ExtAnimCtl` queues its `AnimName` with the
  controller's range; clips of a whole file (`add_file`, `mount_file`) that no `ExtAnimCtl`
  names are queued over the file's roots. `ModelBuilder::finish` resolves each name in the
  controller's own file, then in the `.anm` files, and binds it with `ClipBinding::new`:
  track node names match model node names by the angle-bracket rule (`anim::binding_key`:
  `<Body>105` binds as `Body`), first match in the subtree of the controller's node. Clips
  that drive no node of the model (crew `.anm` clips: the characters are not mounted) are
  dropped with a debug log.
- What animates in the data (details: `anm.md`, "What drives which clip"): gun traverse and
  elevation (stock: the 20 mm flak mounts on 7 of 64 units, with the 1941 loadout also the
  Type VIIC's 88 mm deck gun), gun-crew figures and crew-position clips (not bound: their
  models are not part of units), mod door and deck-gun clips. Rudders, propellers, radars and
  flags have no clips; they belong to code-driven controllers (`AxisRotation`, `obj_Turret`, …).

## Rendering an animated model

`SceneImporter::add_model` returns `ModelInstances { world, parts: Vec<Range<usize>> }`: the
scene instances (one per submesh) of each part. Each frame: `pose.reset`, `pose.apply` for the
playing bindings, `pose.compose`, then `ModelInstances::update(pose.part_transforms(&model),
&mut uploaded.instances)` rewrites only instance matrices; meshes and materials stay uploaded
(`update_desc` does the same on a `SceneDesc` before upload). Scene bounds are not updated
(the rest bounds are close enough for framing; shadow casters use the per-frame instances).

## Viewer

`P` play/pause (loops), `,`/`.` previous/next clip (clips with the same name on several mounts
play together); the status bar shows clip, time and state, the window redraws continuously
while playing (real frame time). `--anim <name>` selects a clip (the window starts playing it),
`--anim-time <s>` poses that time (the first clip without `--anim`; the window starts paused).
Headless example (Type VIIC 1941, deck gun turned a quarter of the way round):

```
cargo run --release -p opensh-viewer -- --data ../assets/stock --unit data/Submarine/NSS_Uboat7c/NSS_Uboat7c.dat --date 19410601 --anim 88mm_UDeck_Gun_High_oriz --anim-time 0.5 --screenshot ../tools/local/render/anim.png
```

## Vertex morphs (`opensh_assets::morph`, `opensh_render` morph pass)

Meshes whose node carries a `MeshAnimation` or `SynchroMesh` controller morph
(`morph::is_morph_class`). Six drivers:

- **Own loop**: the morph track of the mesh's own file (target = the mesh record), looped
  on game time from a phase by the node (*ours*: a ship's flags do not wave in step):
  nation flags, pennants, sails, harbour figures and oarsmen. A figure whose clip no gun's
  crew manager lists keeps this loop.
  OAE's victory pennants on the player's tower likewise (`PennantModels::pose_morphs`).
  The placed harbour and settlement pieces (figures, flags, birds) likewise: the harbour
  build (`opensh_app::harbour`) keeps each morphing library part's built mesh, shared by all
  its placements in an area (they move in step, phase by part), and lists it in the file's
  `Model::morphs`; `Land::pose_morphs` loops an area's rigs while its morphing placements
  lie within `MORPH_RANGE`, before `World::pose_morphs` blends (cost per library part of
  an area, not per placement). Morph nodes without a track (a motorcycle, one worker in
  stock) stay in their stored shape. The viewer's coast view does not pose them.
- **Fitting**: the boat's raised flag plays the hold clip's morph (`FLG_Play`) while the
  flag is up and past its up clip (`FittingRig::wave_time`); the rest shape otherwise.
  Stowed, the flag is not drawn (`rendering/moving-parts.md`, "Fittings").
- **Deck crew** (`opensh_assets::deck_crew`, OAE): each figure's graph (`CoD_…`) runs on the
  crew's `GraphRunner`, fed the simulation's wave (`Fittings::deck_crew_clock`,
  `simulation/fittings.md`, "Waving"): a run (`DeckRun`) starts when the crew comes up or
  a wave ends, and the graph is given its wave order (`DeckFigure::wave_cue`, `Ahead_slow`)
  when the wave starts. `DeckFigure::advance` replays the run's choices (clip ends, the
  cue at its time, draws seeded per figure and run), so a figure drawn always or only now
  shows the same. The clip's body morph goes to the GPU, its head and headgear tracks
  move their instances (bound without the rest correction, as the crew kit). Below deck
  (stowed) the figures are not drawn (`rendering/moving-parts.md`, "Fittings"); their
  bodies keep the stored shape. GWX's deck crew has no animation in the data.
- **Lifeboat crews** (OAE, GWX): the crew files' figures loop their own morph like the
  first driver, posed by `HazardModels::pose_morphs` while a lifeboat is listed
  (`game/sea-floor-and-hazards.md`, "Hazards").
- **Tower gun crews** (`opensh_assets::tower_crew`, OAE and GWX): a tower figure
  `P_<gun>_CT<n>` without a track of its own plays the crew library's clip `P_<gun>` (the
  library figure `<P_<gun>_AXA>` under `DMY_<gun>`; *our reading* of the names) at the clip
  time of the elevation of the unit's first gun of that type (`GunAims`; with each round's
  kick as the deck figures take it, `world::guns::CREW_KICK_DEGREES`), mapped by the
  model's `ExtAnimCtl` naming the clip (`Model::ext_drivers`; 20 mm: −5..75°); without
  that gun or driver, the clip's start (*ours*).
- **Ship gun crews** (`opensh_assets::morph::gun_crews`, `opensh::world::morphs`): a
  gun root with a crew manager (`MngExtAnim`) and a clip list gets the crew figures its file
  places (scene instances under the gun's nodes, resolved by the library index) built into
  its subtree, each right after its dummy's own nodes, so the training and elevating parts
  that hold the dummy move them with the mount. Each crew dummy whose
  `ExtAnimCtl` names a listed clip binds that clip to the figures below it: the body's
  morph track (in place of the body's own loop) and the headgear's transform track. The clip is looked for in the dummy's
  placed files, the gun's file, then any library file holding a clip of that name (the
  library index), then the `.anm` files. A track binds its own figure name first; a figure
  of a variant file whose name is the track's plus an alphanumeric suffix (`_BR`) binds
  when the track's own name is not there (*our reading*). The clip time is the elevation of
  the gun's mount (`GunAims`, with each round's kick, `world::guns::CREW_KICK_DEGREES`),
  held in the manager's range (*data*: the gun libraries' `MngExtAnim`, −5..75° in all sets) and spread over the dummy's range onto
  the clip: −5° gives the first key, 75° the last. A gun without a laid mount poses at 0° (*ours*).
  A body placed on several mounts of one model gets a mesh of its own per mount; across the
  units of a class the last unit posed wins, as for every morph. The headgear moves its
  instances per unit (`MorphRigs::pose_gun_crew_instances`, after the gun's own pose).

| Item | Purpose |
|------|---------|
| `MorphBase` | A morphing part's stored mesh and the remap built vertex → stored position (the built mesh splits positions by UV). |
| `MorphData`, `MorphFrame` | Decoded frames: positions quantised to 16 bits per axis over each frame's bounds, normals octahedron-encoded (2 × i8), the stored mesh appended as the rest frame. Keys thinned to `MAX_MORPH_RATE` 30/s (*ours*; GWX flags store 50–125/s). Cached in `AssetCache` by source (64 MB LRU), so a mesh shared by many nodes decodes once. |
| `MeshMorph`, `MorphPose` | A morph with its remap; `pose_at`, `looped`, `rest`; `sample` is the CPU reference. |
| `PartMorph` | Per `Model::morphs` entry: node, mesh, base, own morph. |
| `GunCrew` | A ship gun crew: gun root, crew dummy, the manager's and the dummy's ranges, the clip, the bodies it morphs and the headgear binding; `time_at(degrees)`. |
| `Renderer::share_morph`, `bind_morph`, `pose_morph`, `apply_morphs` | The GPU side: the frames are uploaded once per `MorphData` (reference counted), bound to scene meshes with a vertex map; `apply_morphs` runs one compute pass (`morph.wgsl`) that blends two frames into each posed mesh's vertices (its range of the shared vertex buffer, bound by offset; `renderer/morph.rs`), before the frame. A pose already written dispatches nothing. Without compute shaders the meshes keep the stored shape. |
| `opensh::world::morphs::MorphRigs`, `World::pose_morphs` | Per loaded model its rigs; each frame the drawn units within `MORPH_RANGE` 2500 m (*ours*) are posed from game time (the player's boat last, so its flag and crew win on shared meshes). Harbour areas keep rigs per library file (`opensh::land`, `Land::pose_morphs`). |

Camera rule: a pose is a function of game time and the player's fitting state; the camera
only chooses which models are posed, and a model seen again is posed from the time then.
Units of a class share scene meshes, so they wave in step. Every pass (forward, shadow,
reflection) sees the morphed vertices. For the motion vectors, a mesh's first blend since
the last frame keeps the positions it replaces in a buffer of the mesh's own, which the
motion-vector pass reads (`temporal.md`, "Motion vectors"); the morph pass therefore needs
five storage buffers per stage.

## Gulls (`opensh_present::gulls`, `opensh::world::gulls`)

The world scene's flock controller (`BirdCtrl` on the `Dummy` node of `data/scene.dat`,
one in every set, without properties: *data*) brings out a flock of ten gulls (*reference*)
near land. The rule works in scene units of 10 m (*reference*; A?: the scale is to be
confirmed by observation); the harbour pieces' own looping birds (above) are apart from it.

- **Lattice**: the flock steps at 20 Hz of game time (`STEP_S`), its draws seeded by the
  run's seed (`PlayerView::seed`), as a pure function of game time, the player's path, the
  units and the land (`FlockWorld`): `Flock::advance` steps up to a time, so a flock
  stepped every frame and one caught up at once are the same. The game steps it every
  frame whether the world is seen or not (`World::update_gulls`), each lattice time taking
  the boat and the units interpolated between the two frames' poses; the camera never
  feeds it. A clock going back, or a gap over an hour, starts it afresh, hidden (*ours*).
- **Land**: once a game second (*reference*) the land near the boat: the terrain's
  one-degree land-mask cells, the boat's and the eight around it (A?: "one cell" read as
  the mask's cell), each cell's land pixels and their centre read once (`LandCells`),
  weighted together into the land's centre. Without land data there are no gulls.
- **Coming out**: land near and the flock in: the birds appear 100 units (1 km) from the
  boat toward the land's centre at 4 units (40 m) (*reference*), each scattered up to 3
  units across and a quarter of that up or down (*guess*), and the gulls are heard.
- **Goals**: the birds hold over the boat at 4 units for 150 s; then, at each look, a ship
  within 80 units of the boat is followed (over her at 4 units) while she stays within 160
  units, for at most 150 s (*reference*); the next look after a follow waits another 150 s
  (*ours*). With no ship they circle the boat on (20 sin t, 2 (sin t + 1), 20 cos t) units,
  t = game time / 30 s: one turn in about 188 s at 0–40 m (*reference*). With the land
  gone they head back to the land last seen (*ours*), and the flock is hidden once no bird
  is within 100 units of the boat (*reference*).
- **Flying**: alignment with the other birds' mean velocity × 1.5 per second and steering
  to the goal at half weight (*reference*; no separation term), each bird to its own
  seeded place up to 2 units around the goal (*ours*: without it the flock would gather on
  one point), at up to 15 m/s (`CRUISE`, *our fit*: a gull's cruise) slowing over the last
  8 s (*ours*); a push away from a unit within half its length and 0.5 units, a climb
  below 2.1 units over the sea or the ground (the height *reference*, both pushes
  *guess*), damping 0.1 per second (*guess*); speed held within 0.1–1 velocity units at 6
  units a second each, 6–60 m/s (*reference*); bank 20 × the turn rate into the turn
  (*reference* factor), within ±1.2 rad (*ours*). Circling the boat the birds fly about
  6.5 m/s.
- **Drawing**: each bird is the library's gull (`data/Library/Pescarus.dat`, *data*: 64
  vertices, 1.97 m across the wings) in a scene of its own, so each flaps on its own phase
  (0.37 s apart, *ours*) of its file's wing morph (36 frames over 1.17 s, *data*), centred
  on its bounds and turned head first, back up (`GULL_TURN`, *our reading*: the file holds
  the bird on its side, head +Z, back −X); drawn between its last two lattice steps, one
  step behind the flock, so it moves smoothly at any frame rate (`Flock::drawn_position`),
  within 3 km of the render origin (*ours*), posed only while the world is seen
  (`World::pose_gulls`). The model loads the first time the flock comes out.
- **Calls**: the same state gives the gulls' calls (`World::gulls_heard`, the flock's
  centre, `GameAudio::set_gulls`): the random playlist on the flock's node in
  `data/scene.dsd` (*data*, every set: `Animations.Seagulls.Seagull`, a random one of its
  files every 5–20 s, the first at once; its `AmbientVolume` heard above the water only).
- **Tests**: unit (`opensh-present` `gulls`): the same flock stepped every frame or caught
  up, placement toward the land, the circle's period (one turn about 188 s), hidden once
  the land is gone, a ship followed within the ranges and for at most 150 s, a clock going
  back, the birds drawn smoothly between steps; (`opensh` `world::gulls`) a cell's land centre, interpolation between frames, the
  model's turn; (`opensh-gamesound` `ambience`) the calls' timing and where they are heard.
  Real data (`real_gulls`, `#[ignore]`): in every set the flock controller, the gull model
  with a moving wing morph, the calls' playlist, land off Brest and none in mid-ocean.

## Tests

- Unit (`opensh-assets`): `frame::rotation_key` against node Euler angles; linear and held
  positions, short-arc slerp, pivots, duration/wrap/driver mapping, binding keys, hierarchy
  following an animated parent, rest-pose correction; `anim::curve_tests`: flag bytes,
  hand-made tracks for linear, step and Bezier, Bezier rotations unit length on the short
  way, key 0 replaced by the start pose (also through pivots), scalar tracks on their curve.
  `opensh-render` import: part → instance ranges and `update_desc`.
- Unit (`opensh-assets::crew`): graph decoding and runner (events, idle loops, talking
  waits, reproducible random branches), playback with cross-fades into an order, a clip with
  the start-from-current flag running from the figure's pose to its key 1 with no
  cross-fade (`clips_with_the_flag_start_from_the_pose_without_a_fade`), transform
  and body blending, quantised poses and the rest remap, the loader's firing cycle, the
  bridge sweep, the bridge watch turning to a contact on the starboard beam (world-space
  direction through the socket and boat transforms) and scanning again once it is lost, the
  watch officer scanning his outboard beam and turning back to rest the short way
  (`the_watch_officer_scans_outboard`), a man walking from seat to seat and out (`walk`), the walking clip faded in and out with the man facing his path and turning back (`walking_men_play_the_walk_clip_and_face_the_path`), the eye's gaze within its
  limits (`eyes`), masked morph frames, blinks and mouth shapes on a face, lip-sync keys and
  the loudness envelope, crew life gating walks, tired pace and mood faces
  (`crew_life_gates_walks_tired_pace_and_mood_faces`), the `Camera` condition following the
  view, the eyes turning to it within their limits over `TargetToTarget` and the recorded
  timeline left alone by the viewer attention, torpedo outcomes, the surfaced shake standing in
  for `Prey`, `TrueDebug`, compartment moods, mood faces and hanging lids, rank cells and patch composition, socket → station mapping,
  roster reading, assignment, morph decoding (with offset), baked-frame lookup.
  `opensh` (`world::crew::cues`): order names, shocks and the boat-state decay (surfaced:
  `ReadyForShakeSurface`), the boat's own torpedoes' hits and misses, moods averaged over
  the living men and the living men per compartment, a docked career port giving the
  watch its harbour state, the reaction clocks' save round trip. `opensh-render`
  (`interior`): at one game time the room's crew in the same clips, poses and places and the
  hanging item at the same swing whether drawn all along (at rest, turned and zoomed,
  looking around, the free camera), entered and left, or never drawn before, hidden only at
  the eye's own seat; a room not shown does no animation work (counters). `opensh`
  (`world::crew`): the bridge watch in the same state drawn every frame, now and then or
  only at the end, and no work while not drawn.
- Real data (`real_crew`, `#[ignore]`): every roster's looks assemble on stock/OAE/GWX
  (623 / 619 / 619 men, 14 / 40 / 70 distinct looks), every boat's rooms and conning towers
  have manned sockets with clips binding the figure, body morphs decode to a man-sized,
  smooth shape, heads stay on the morphed necks over the idle loops of every command room
  and while its men walk (the walking clip is in every set and walks in place within 0.1 m);
  every graph decodes and its reachable clips bind and carry bodies; every command-room
  crew reacts to an alarm, a depth-charge shake, a surfaced shake, a hit and a miss (all 4
  boat types of each set); every head's face decodes (4 expressions, 4 speech
  sets, blinks and mouths of millimetres to centimetres; the scared face and the tired lids
  move it, the lids less than a blink) and the lip-sync tables load (stock 12 tables, 12784
  phrases; OAE 12766), with keys for the newly voiced equipment and rough-sea lines.
- Real data (`opensh` `real_bridge_crew`, `#[ignore]`): every boat's outdoor crew of the
  three sets (1941), scanning for a minute and turned to ships and aircraft on eight
  bearings, put vertex by vertex through the game's own bridge, binocular and UZO views
  with `in_the_eyes_way`: no man within 4 m in the binoculars or the UZO, ever; while
  scanning no lookout's or officer's head in the middle 30 % of the bridge view (nearest:
  GWX's type VIIC officer at 0.32 of the half-width, the stock type VIIC officer at 0.38),
  and on the stock boats none of them in front of the UZO's head.
- Unit: morph remap, octahedron normals, poses blending with the rest last, key thinning
  (`morph`); a ship gun crew posed at −5° and 75° shows the clip's first and last keys, a body
  shown by an earlier crew gets its own mesh (`morph`); the manager's body, the elevation
  spread and held, variant figure names binding only without their own name
  (`anim::gun_crew_tests`); the headgear at −5° and 75°, the round's kick and a crew clip
  replacing the figure's own loop (`opensh` `world::morphs`); deck-figure replay drawn always or only now, head tracks, the wave order
  starting a wave drawn always or only now (`deck_crew`); tower figure names
  (`tower_crew`); a placed library file's morphing part becomes one node and one morph of
  its model, shared by its placements (`opensh_app::harbour`);
  `opensh-render` `gpu_morph_matches_the_cpu_reference` (compute pass vs `sample`, repeated
  pose dispatches nothing, rest, removal).
- Real data (`real_morph`, `#[ignore]`): every `MeshAnimation` or `SynchroMesh` part of the
  model folders builds a base and its own morph decodes, moves and stays finite (stock 112
  parts, 95 own; OAE 408 / 323; GWX 327 / 272; `MeshAnimation` alone gave 73 / 58, 367 / 284,
  268 / 215); OAE's 9 deck figures play idle and wave clips with moving
  bodies, and wave only once given the wave order. `real_fittings_tower_crews`: the packs'
  tower gun crews' clips fit and move (OAE 10, GWX 17 figures); `real_fittings_pennants`:
  every OAE pennant's own morph moves. `real_fittings_flag_waves`: every OAE/GWX boat's flag waves (frames stored/kept
  100/100, 419/210), only once up.
- Real data (`real_placed_figures`, `#[ignore]`): every placement file of
  `data/Terrain/Locations` resolves its instances against the library index (printed per
  location by library file stem and piece; the instances that resolve to no piece are
  printed with their name and target: in stock six `WaterTower01` instances of Bordeaux and
  Brest name a node no data file has), and every morphing or
  figure part of each placed piece and of each playable boat is listed with the source the
  loader resolves for it (own loop, fitting, deck clip, tower clip, gun crew clip). Parts without one are
  printed as rest with location, piece and node: a morph node without a track, a mesh with
  a track in its file but no morph controller on its node, or a figure-named mesh (`<P_…>`,
  `Body…`) without a morph controller. `real_placed_figures_gun_crews`: every gun crew
  manager of the model folders, its gun built alone, binds at least one figure, or is
  printed with its data cause: no clip list (the player's damaged deck guns), no
  `ExtAnimCtl` naming a listed clip, or no figure placed under the linked dummies (a
  placement whose target no library file has). Counts printed per set (managers binding /
  all, figures): stock 16 / 18, 30; OAE 106 / 112, 272; GWX 58 / 72, 141.
- Real data (`real_anim`, `#[ignore]`): every clip of stock/OAE/GWX loads and samples finite
  (427 / 576 / 504 clips), pivot rule and first keys vs rest, every unit's bindings pose
  finitely and start at rest, the VIIC deck gun turns 180° about the vertical at half its
  traverse clip. Counts: `anm.md`, "OpenSH reader check".

## Not yet

- The kind-0 light tracks are decoded and sampled (`ScalarTrack`) but not yet driven from
  the lights that own them: the lightning flash (`opensh_world::storm`) samples its keys
  linearly, and OAE's buoy light is not placed.
- The step curve on scalar and vector tracks is the earlier key held.
- Morphs on the CPU without compute shaders.
- Morphs of the harbour pieces in the viewer's coast view (the game poses them).
- Crews of other boats; the graphs' timer conditions.
- Decorations on the rank patches (the rosters give none).

Crew figures (rosters, sockets, idle clips, reactions, faces, movement): `animation-crew.md`.
