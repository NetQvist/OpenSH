# Animation

Keyframe animation of model nodes from the original data's controller tracks. Data side:
`notes/formats/anm.md` (tracks, quaternions, pivots, which controller plays which clip) and
`notes/formats/controllers/dat-motion.md` (`ExtAnimCtl`, `MngExtAnim`). Code: `opensh-assets::anim`
(data model, sampling, binding, poses), `opensh-render::import::ModelInstances` (part →
instance map), `opensh-viewer/src/anim.rs` (playback). Frame conversion only in
`opensh-assets::frame` (ADR 0011); time and determinism per ADR 0013.

Status: **v1** — node transform clips play (gun traverse and elevation). Crew figures
(below) play their station's idle loop, including the body's vertex morph (decoded and baked).
Gun crews follow their gun's lay through `Driver::time_for`. Meshes with their own morph
(flags, pennants, sails, harbour figures), the boat's raised flag and OAE's crew on deck
morph on the GPU ("Vertex morphs").

## Data model (`opensh_assets::anim`)

| Type | Meaning |
|------|---------|
| `Clip { name, source, tracks, morphs, unresolved }` | One `AnimationObject` of a `.anm` or `.dat` file. `duration()` = last key time over all tracks (keys start at 0 in all data). Immutable, shared as `Arc<Clip>`. |
| `NodeTrack { node, flags, pre, post, rest_translation, rest_rotation, positions, rotations }` | One driven node. Keys `Key<Vec3>` / `Key<Quat>` sorted by time (`f32` seconds as stored), already in the engine frame. `pre`/`post` are the pivot terms from the transform track. |
| `MorphClipTrack { node, keys, frame_count, vertex_count }` | Vertex-morph track of a clip; the crew decode it (`crew`), the fittings and deck crew through `morph` below. |
| `ClipBinding { clip, root, targets, adjust, driver }` | A clip bound to a `Model`: per track the model node it drives (`None` if not found), a left correction that keeps the model's stored rest transform exact (identity where the pivot rule holds), and the `ExtAnimCtl` value range. |
| `Driver { min, max }` | `ExtAnimCtl` `MinValue..MaxValue`: `time_for(value, clip)` maps the controlling value (elevation, bearing) linearly onto the clip (Likely). |
| `Pose` | Local and model-space transforms of every model node: `new`/`reset` (rest), `apply(binding, t)`, `compose`, `world()`, `part_transforms(model)`. |
| `Wrap::{Loop, Clamp}` | What the caller does past the end; the data has no readable loop flag. |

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

- Position keys: linear. Rotation keys: spherical-linear on the short arc (glam `slerp`). Before
  the first key the first value holds, after the last the last one; no keys → the transform
  track's rest value. No tangents or step flags exist in the data.
- Local transform of a driven node: `pre · T(position(t)) · R(rotation(t)) · post`
  (`NodeTrack::local_at`), in the engine frame. At the rest values this is the node's stored
  transform (stock 39/39).
- `Clip::sample(t) -> Vec<Mat4>`: per track, the local transform at `t` seconds.
- Hierarchy: `Pose::compose` multiplies parent world × local in node order; parts read the world
  transform of their node.
- Time is `f64` seconds into the clip; sampling is a pure function of (clip, t), so results are
  reproducible (ADR 0013). A simulation will turn its integer ticks into clip time.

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
(`notes/formats/anm.md`, "Mesh morphs in `.dat` files"; `morph::is_morph_class`). Six drivers:

- **Own loop**: the morph track of the mesh's own file (target = the mesh record), looped
  on game time from a phase by the node (*ours*: a ship's flags do not wave in step):
  nation flags, pennants, sails, harbour figures, oarsmen and gun crews of ship libraries.
  OAE's victory pennants on the player's tower likewise (`PennantModels::pose_morphs`).
- **Fitting**: the boat's raised flag plays the hold clip's morph (`FLG_Play`) while the
  flag is up and past its up clip (`FittingRig::wave_time`); the rest shape otherwise.
- **Deck crew** (`opensh_assets::deck_crew`, OAE): each figure's graph (`CoD_…`) runs on the
  crew's `GraphRunner`, fed the simulation's wave (`Fittings::deck_crew_clock`,
  `simulation/fittings.md`, "Waving"): a run (`DeckRun`) starts when the crew comes up or
  a wave ends, and the graph is given its wave order (`DeckFigure::wave_cue`, `Ahead_slow`)
  when the wave starts. `DeckFigure::advance` replays the run's choices (clip ends, the
  cue at its time, draws seeded per figure and run), so a figure drawn always or only now
  shows the same. The clip's body morph goes to the GPU, its head and headgear tracks
  move their instances (bound without the rest correction, as the crew kit). GWX's deck
  crew has no animation in the data.
- **Lifeboat crews** (OAE, GWX): the crew files' figures loop their own morph like the
  first driver, posed by `HazardModels::pose_morphs` while a lifeboat is listed
  (`game/sea-floor-and-hazards.md`, "Hazards").
- **Tower gun crews** (`opensh_assets::tower_crew`, OAE and GWX): a tower figure
  `P_<gun>_CT<n>` without a track of its own plays the crew library's clip `P_<gun>` (the
  library figure `<P_<gun>_AXA>` under `DMY_<gun>`; *our reading* of the names) at the clip
  time of the elevation of the unit's first gun of that type (`GunAims`), mapped by the
  model's `ExtAnimCtl` naming the clip (`Model::ext_drivers`; 20 mm: −5..75°); without
  that gun or driver, the clip's start (*ours*).

| Item | Purpose |
|------|---------|
| `MorphBase` | A morphing part's stored mesh and the remap built vertex → stored position (the built mesh splits positions by UV). |
| `MorphData`, `MorphFrame` | Decoded frames: positions quantised to 16 bits per axis over each frame's bounds, normals octahedron-encoded (2 × i8), the stored mesh appended as the rest frame. Keys thinned to `MAX_MORPH_RATE` 30/s (*ours*; GWX flags store 50–125/s). Cached in `AssetCache` by source (64 MB LRU), so a mesh shared by many nodes decodes once. |
| `MeshMorph`, `MorphPose` | A morph with its remap; `pose_at`, `looped`, `rest`; `sample` is the CPU reference. |
| `PartMorph` | Per `Model::morphs` entry: node, mesh, base, own morph. |
| `Renderer::share_morph`, `bind_morph`, `pose_morph`, `apply_morphs` | The GPU side: the frames are uploaded once per `MorphData` (reference counted), bound to scene meshes with a vertex map; `apply_morphs` runs one compute pass (`morph.wgsl`) that blends two frames into each posed mesh's vertices (its range of the shared vertex buffer, bound by offset; `mesh_pool.rs`), before the frame. A pose already written dispatches nothing. Without compute shaders the meshes keep the stored shape. |
| `opensh::world::morphs::MorphRigs`, `World::pose_morphs` | Per loaded model its rigs; each frame the drawn units within `MORPH_RANGE` 2500 m (*ours*) are posed from game time (the player's boat last, so its flag and crew win on shared meshes). |

Camera rule: a pose is a function of game time and the player's fitting state; the camera
only chooses which models are posed, and a model seen again is posed from the time then.
Units of a class share scene meshes, so they wave in step. Every pass (forward, shadow,
reflection) sees the morphed vertices. For the motion vectors, a mesh's first blend since
the last frame keeps the positions it replaces in a buffer of the mesh's own, which the
motion-vector pass reads (`temporal.md`, "Motion vectors"); the morph pass therefore needs
five storage buffers per stage.

## Crew figures (`opensh_assets::crew`)

A figure is assembled from the crew data (`notes/content/presentation/interior-and-crew.md`, "Crew
figures"): the body mesh, a head at the body's `01_DMY_Head`, headgear at `01_DMY_Helmet`
(the officer's cap or the sailor's sidecap; the headset instead at the radio and sonar
posts), binoculars at `DMY_Binocular01` / `DMY_HBinocular01` when the station's clip uses
them. Skins by index: the body's untextured materials take the set's
`0n_<OFF|POS>_Body01_D` (index wrapped to the skins present), the neck (`Gat`) the head's
skin, the rank patches (`Rank_Deco`) the rank atlas `Rank_Deco_ND`; heads and caps their
folder's `_D` texture. The crew materials' `selfillu` maps are bump maps, not light maps:
dropped (with the colour tint `ModelBuilder` gives a light-mapped material on a mesh
without the map's UVs). Clips are bound without the rest correction of "Loading and
binding": a crew clip's transform tracks rest at the clip's first pose, not at the body
file's T-pose sockets.

| Type | Meaning |
|------|---------|
| `CrewLook { set, head, body, skin, helmet, grade, qualification }` | One man's look (from a roster section, `default_for`, or `default_from` the roster: an empty station takes the look of a rostered man of its kind, so the set's headgear shows; `Grad` 0–8 and `Qualification0` pick the rank patches). |
| `RosterMan`, `roster`, `read_roster`, `roster_label`, `roster_path` | The crew configs (`Cfg/crew_config_<II/VII/IX/XXI>_<n>.cfg`): type (0 sailor, 1 petty officer, 2 officer), compartment, look. Names are never read. |
| `Station` | What a socket is for (`Chief`, `HelmAft`, `HelmFore`, `Navigator`, `Pump`, `Weapons`, `Radio`, `Sonar`, `Lookout`, `WatchOfficer`, `DeckGun`, `Flak`), its compartment and whether an officer stands there. |
| `CrewSocket { node, name, station, alternate, graph, clip }` | A `DMY_Soclu_*` node of a model (`Model::crew_sockets`, filled while building any model): its state graph or `ExtAnimCtl` clip. `alternate`: a second set at the same places (`POSR_*`, `UZOR`), never manned. |
| `assign(sockets, roster, fill)` | Which man stands where: officers by rank first, then men of the socket's compartment; `fill` sockets nobody is rostered for get a default look. |
| `BodyMorph`, `BodyRest`, `BodyFrame`, `BakedClip` | The body's vertex morph decoded (`notes/formats/anm.md`, "Vertex morph data": dense or masked frames, i16 × scale + offset) and baked at 12 frames/s (at most 64 frames) as the stored positions quantised to 16 bits over the clip's bounds; `BodyRest` maps them onto the built body mesh and recomputes the normals (`mesh_for`). |
| `graph::StateGraph`, `GraphRunner` | A station's `StateMachineClass` decoded (`notes/formats/controllers/README.md`) and run: event branches every update, polled branches when the queued clips have played, branches without clips followed at once (at most 16 a step). `reachable_clips` gives the clips of branches the runner can take (unmodelled conditions left out): those are baked. `UboatState InHarbor` / `InHarborNeutral` hold as long as the boat is in that port (the graphs loop their harbour clips through them); the other `UboatState` branches fire once when the state begins. |
| `CrewCues { state, orders, shock, collision, speaking, outcome, moods, watched, men }` | What the crew reacts to: `UboatState` (`BoatState`, with `ReadyForShakeSurface`), acknowledged orders under the graphs' names (`Order X`, groups `AnyManeuver`, …, rudder value for `OrderPositiveVal/NegativeVal`), a shock strength for `OnHitGreaterThan`, a collision, who speaks (`IsTalking`, `HasExtMsg`, the mouth), the boat's torpedo hitting or missing (`AttackOutcome`: `UboatState Hunter_Success` / `Hunter_Failed`), the men's fatigue and morale per compartment (`CompartmentMood`), the contact the bridge watch looks at (`Sighting`: its bearing from the bow now and whether it flies; for `IsContactTarget` and `RotateToTarget`), the living men per compartment (`men`: which seats are manned). Orders, shock, collision and outcome are events: one update; the boat's state, the watched contact and the rest are states. |
| `Camera on` / `off`, `EyeballSetTarget CrtCamera` | The camera never feeds the crew (the observer's rule: the camera does not affect the world; `instructions/code-conventions.md`): `Camera on` never holds and `Camera off` always does, so no man turns to the player's eye; `EyeballSetTarget` (whose only target in the data is the player's eye) is ignored and the eyes look ahead. |
| `eyes::EyeBall` | The heads' `EyeBall` controllers (one per eye node: up and down 7°, sideways 18°, 0.4 s from target to target, read as degrees and seconds, Likely) and the aim of an eye at a target within them (`gaze_to`, `clamp`, `turned`); nothing aims the eyes now (no game target). |
| `GraphRunner::watch`, `Station::watch`, `Watch::facing`, `CrewSet::face_watch` | The bridge watch and contacts (below, "Bridge watch"). Each lookout and the watch officer has a sector: centred on the way his socket faces at rest (`Watch::facing`: the socket's −Y in the host model, read from the data; without the transforms by the socket's name: `POS_NE` the bow, `SE` the starboard beam, `SW` the stern, `NW` the port beam), ±45° for a lookout (`LOOKOUT_SECTOR_HALF_DEGREES`), all round for the watch officer; `Watch::scan` centres the scanning sweep (0 for a lookout, the officer's outboard beam: `Watch::outboard`, below). `IsContactTarget` holds while there is a watched contact (argument `0`: a ship, `1`: an aircraft, none: any); `RotateToTarget` turns the man toward it as far as his sector allows (`Watch::turn_to`, `Sweep::Target`) and keeps following its bearing. |
| `walk::Walk`, `walk::Stride`, `CrewSet::manned`, `CrewSet::walk` | Men walking between stations. `manned` gives each figure a seat while its compartment has living men (in figure order, as many as there are men; no figures in the data's crew: every seat). A man leaving a seat while another seat of the set is taken walks over to that seat and becomes its man; others come from and go to the set's entry (the middle of its seats). Straight lines at 1.2 m/s (*guess*): the rooms and conning towers have no walk paths in the data (`notes/content/presentation/interior-and-crew.md`). A walking man plays the walking clip `WALK_CLIP` (the deck-gun crew's `POS_88_mers1`, the data's only walks; a 2 s body morph walking in place, looped; no node tracks, so the head keeps its stored place on the standing body), cross-faded in from his station pose and out into the station's clips when he arrives (the graph waits meanwhile), and turns to face the way he walks (`Stride`: the seat's rest transform from `face_watch` turns the host-space direction into a turn about the seat's up axis; 270°/s, *guess*), back to the seat's way at the end. Gun crews appear and go at once (they turn with their gun); at a gun station (F10, F11: `opensh::world::crew`) the crew of the mount looked from is hidden, and any man within 6 m in front of the camera (`GUN_VIEW_CLEAR`; observed: no crew in view at either station). The first update places everyone without walking. |
| `CrewSet::take_phrases` | The voice lines the graphs said (`PlayPhrase`): the game says the crowd lines (the planesman's cheer `Ono_Cheers04`, the packs' `Ono_Cheers01`; `GameAudio::say_crowd`, `documentation/game/sound.md`); the officers' lines there (`ChE_P_Crash_dive`, `WaO_K_Ship_spotted`) are left to the reports, which say them with their numbers. |
| `face::mood_expression`, `face::tired_lids` | The face from the men's mood: the graph's calm expression turns scared below morale 0.35; the lids hang from fatigue 0.3 up to 0.45 closed at full fatigue (*guesses*). |
| `face::FaceRig`, `FaceState` | A head's face morphs (`notes/formats/anm.md`, "Face clips"): expression with open/closed eyes (blinks at the head's `FacialExpression` timing), mouth shapes of the speech set; `mesh(state)` the posed face. |
| `lips::LipTable`, `mouth_at`, `envelope` | The lip-sync tables (`Phrases_Voice_<n>.dat`, folder from `Cfg/Localization.cfg`) as (time, shape) keys per phrase stem; the mouth between two shapes at a time. Without a phrase: a level from the voice line's loudness (`envelope`, `MouthPose::from_level`). |
| `ranks::RankTable` | `Ranks.ini`: the rank and qualification cells cut from the rank atlas into the patch texture the `Rank_Deco` material shows (officer, petty officer, seaman insignia by grade; the qualification; decorations are not given in the rosters). |
| `CrewKit` | Caches: parts, state graphs (`data/Library/*.dat` holding `StateMachineClass`), figures per (look, gear), baked clips, face rigs, rank textures. `crew_for(vfs, cache, model, roster, fill)` / `crew_on(.., sockets, ..)` give a `CrewSet`; `bytes()` its CPU memory. |
| `CrewFigure`, `CrewSet` | Per figure: socket, station, look, model, its clips, graph runner. `update(time, cues, value)` runs the graph (or loops the idle clips without a graph; a gun crew's clip at the gun's value; the loader's `…_fire` clip at the seconds since the shot), cross-fades 0.25 s between clips (node transforms by scale/rotation/translation, the body by its positions), turns the figure for the bridge sweep (`StartRotate`, ±45°, about the socket's up axis) and to a contact (`RotateToTarget`, 45°/s) and sets the face. `part_transforms()`, `body_pose()` / `body_mesh()`, `face_state()`, `facing(socket)` (the way he faces now, turn included). |

State graphs: a station's graph starts in its calm idle state and moves on the cues: the
command room's men turn to the speaker on an order and answer it, switch to their alarmed
idle when the boat is hunted (`Prey`), brace and stumble under depth charges
(`ReadyForShake`, `OnHitGreaterThan`), the planesmen and helmsman turn their wheels with the
rudder order's sign (nobody turns to the player's eye: the camera is no cue), the planesman cheers when the boat's torpedo hits and sags when it misses
(`Hunter_Success` / `Hunter_Failed`, with the cheer's voice), the chief crouches under fire while surfaced
(`ReadyForShakeSurface`; graphs without those states take it as `Prey`), and the talk states
are left by `TrueDebug` (read as `true`). Tired men play their clips up to 20 % slower
(`TIRED_PACE`, *guess*); their faces show fatigue and low morale (above). The observed account of
the original: `notes/observed/crew/crew-life.md`. Chat (`PlayMsg`, `PlayExtMsg`) is not played; the
game's own speech system says the reports. The bridge watch turns to contacts ("Bridge
watch", below). Faces follow the graph's `FacialChangeSet` /
`LipsChangeSet`; a speaking man's mouth follows the lip-sync keys of the voice line, or its
loudness. Gun crews have no graph: their `ExtAnimCtl` clip on the socket (`POS_88_vert`,
`POS_AA_oriz`, ...) is set by the gun's elevation or bearing; the loader's firing cycle by
the gun's last shot.

### Bridge watch

The lookouts' graph (`POSWatch`) and the watch officer's (`UzoOfficer`) run as the data
has them; the observer's account of the original (`notes/content/presentation/interior-and-crew.md`)
fixes what the data leaves open.

- **Scanning.** From the start state they sweep (`StartRotate 6,0`: 6°/s, *Likely*) back
  and forth over ±45° (`SWEEP_HALF_DEGREES`, *guess*) of their scanning heading
  (`CrewFigure::scan_yaw`): a lookout's own facing (every lookout's socket faces outboard
  from his post), the watch officer's outboard beam (`Watch::outboard`: the beam on the
  side of the centre line his socket stands; his socket itself faces inboard, toward the
  UZO and the captain's place, which his clips turn to; *our reading* of the original's
  bridge view, which shows him at the port rail looking out to port: stock type VIIC,
  socket to port facing starboard, so he scans the port beam). A man placed while
  scanning starts at his scanning heading; turns to rest and to a contact go the short way
  round. With the idle clip
  (`PosW_idle2`) and, at 0.04 per loop each, the random ones (`PosW_ev1..4`, `idle1`,
  `idle3`), the fidgets stopping the sweep while they play (`StopRotate`).
- **A contact.** The watched contact is the last contact the player's boat gained
  (`ContactGained`; ships, boats and aircraft, not torpedoes) until it is lost
  (`ContactLost`, gone or dead) — `CueTracker::on_contacts` in
  `opensh/src/world/crew/cues.rs`, its bearing taken each frame from the snapshot. While
  there is one, `IsContactTarget` holds: every man stops scanning, swings toward it at 45°/s
  (`TARGET_TURN_DEGREES`, *fitted to the observer's account*: a deliberate swing over a second
  or two, not a snap) and raises his binoculars (`PosW_p2p3`, `PosW_p3p4`, then `PosW_idle4`
  held). The man whose sector holds the bearing ends up facing it squarely; the others stop
  at their sector's edge. A man in the middle of a fidget turns when it ends.
- **The watch officer** takes `IsContactTarget 0` for a ship (`UO_ds_bin180` into
  `UO_cs_bin180`, state `…_Target_Sea`) and `IsContactTarget 1` for an aircraft (the
  short-raised `UO_ds_bin30` / `UO_cs_bin30`, `…_Target_Air`): the data's criterion is
  the contact's kind, not its distance (*our reading* of the argument from the state names
  and their `Ship_spotted` / `Aircraft_spotted` messages).
- **Holding and resuming.** After the graph's hold clips the man lowers the binoculars and
  scans again (`…_Resume_Looking`: `PosW_p4p3` / `UO_rs_bin180`, `StartRotate`); while the
  contact is still watched `IsContactTarget` takes him back to it. When the contact is lost
  he leaves the target state at once for the resume state (the clips playing interrupted;
  *ours*) and scans again; a man turned beyond his sweep comes back into it at the turn rate.
- **In port** (`CueTracker::set_harbour` / `Crews::set_harbour`, set every frame by the
  window from the career patrol's docked port, `BoardReader::docked` → `Harbour::of_port`:
  `UboatState InHarbor` at a home base, `InHarborNeutral` at a foreign port; at sea, beside
  a tanker or supply ship and outside a career: none): the graphs stop the sweep (`StopRotate`) and loop
  the harbour clips (`POS_out_port_005`, rarely `_007`); no contact is watched there, so
  nobody turns (the observer's account; the watch officer's harbour states do carry
  `IsContactTarget` branches). Alarms still count in port.
- **Direction.** A turn is about the socket's up axis (−Z); the yaw runs counter-clockwise
  seen from above, the bearings clockwise, so the yaw is the negative turn. Checked through
  the whole chain (the conning tower's socket transforms, the boat's rotation as
  `opensh_sim::pose::pose_rotation`, the figure's yaw) by
  `crew::tests::starboard_contact_turns_the_lookouts`: a contact on the starboard beam
  leaves the starboard lookout facing +90° from the bow in world space and turns the bow
  lookout +45°.
- **Out of the player's way.** At the bridge (F4, its binoculars) and the UZO the game does
  not draw the men standing in the eye's way (`world::crew::in_the_eyes_way`, static per
  post and station, so nobody blinks out while the view or the man turns): at the plain
  bridge view a man whose post is within 20° of the line ahead (`BRIDGE_FRONT_DEGREES`),
  at the player's shoulder (within 0.75 m and 45°, `BRIDGE_SHOULDER`) or on his place
  (0.5 m, `BRIDGE_OWN_PLACE`); through the binoculars and the UZO every man within 4 m
  (`BRIDGE_NEAR`). All *our choices*, against the original's stock bridge view (the UZO
  clear in the middle, the watch officer at the left edge, 32° off the line). On the
  stock type VIIC every man stays drawn at F4; the type II towers' bow lookout or officer
  (stock IID: the officer 7° off, 0.5 m ahead) and the mods' bow lookouts close at the
  player's shoulder are left out there.

Rendering: `opensh-render::import::CrewInstances` gives every figure its own body and face
meshes, rewritten when the pose or face changes (`flush`, `Renderer::write_mesh`;
`documentation/rendering/interiors.md`, "Interiors"); the game puts the room's crew in the interior
(`opensh/src/interior.rs`) and the player boat's bridge watch and gun crews outside
(`opensh/src/world/crew.rs`: surfaced only, as many per compartment as the simulation has
living men there, walking up from the middle of the bridge and down again; drawn within
400 m of the camera, the figure at the camera hidden, and at the bridge stations the men in
the eye's way: `world::crew::in_the_eyes_way`, below); in the rooms the same manning and
walking (`opensh_render::interior`). The crew is a function of the game alone, and a crew
not seen does no animation work (`crew::CrewTimeline`): every frame the host records the
game's cues and who should be at his seat (`record`: a comparison, kept when something the
graphs read changed or an event came), seen or not (every loaded room; the bridge watch
submerged, beyond 400 m or with the boat hidden, and while no view shows the world: a room
or a full-screen map page over the main view without the event camera's inset,
`Crews::record_player`); when the crew is drawn it is brought up to
the game's time (`catch_up`) on a fixed lattice of game time, `CREW_TICK` = 0.1 s apart
(`CrewFigure::tick`: graph, clip timeline, cross-fade bookkeeping, sweep and turns, walks;
no clip sampling), each recorded cue at the first tick at or after it, and posed there
(`pose`: the clip at its time plus the time since the tick, the cross-fade from its source
clip sampled again, the turn and place between the last two ticks). A crew drawn every frame
and one drawn only now run the same ticks and show the same men. Above the data's
`[TIME COMPRESSION] CharacterAnim` (4 in all sets) the figures stand still
(`Crews::freeze`, set by the window each frame): drawn at the game time they stopped at
(`Crews::posed_time`, the rooms' crew and hanging items too), while the game is still
recorded; back at or below it they catch up as after being unseen. Differences, documented:
more than `CREW_CATCH_UP` (120 s) unseen, the men are put back into their stations instead
(`CrewFigure::reset`: graph state kept, the clip phased by the game clock as
(game time + phase) mod length, walks at their ends), not replaying the idle branches'
random picks; a clip change during a cross-fade fades from the clip, not from the blend;
the crew runs on the game clock, so under time compression the men's clips run faster
(above 120 s of game time per frame they are placed anew each frame); voice lines said in a
catch-up more than a second before now are dropped. The camera only decides which figures
are drawn, never a pose or a place; the cues come from `opensh/src/world/crew/cues.rs`. Memory (stock, measured with `CrewKit::bytes`): a type VII
command room's crew 21 MB (6 figures, 132 clips the graphs can reach, faces 1.7 MB); every
room and boat of the set together 36 MB (was 360 MB with a mesh per baked frame). On the GPU
one body and one face mesh per figure.

Viewer: `--interior 7 --crew` (every station of the room), `--unit <boat> --crew` (bridge
and gun crews), `--crew-time <s>` (the crew runs that long), `--crew-cue calm|alarm|shake|
order|speak|fire|surface|hit|tired` (`surface`: shaken surfaced; `hit`: the boat's torpedo hit;
`tired`: every compartment worn out with low morale).

## Tests

- Unit (`opensh-assets`): `frame::rotation_key` against node Euler angles; linear and held
  positions, short-arc slerp, pivots, duration/wrap/driver mapping, binding keys, hierarchy
  following an animated parent, rest-pose correction. `opensh-render` import: part → instance
  ranges and `update_desc`.
- Unit (`opensh-assets::crew`): graph decoding and runner (events, idle loops, talking
  waits, reproducible random branches), playback with cross-fades into an order, transform
  and body blending, quantised poses and the rest remap, the loader's firing cycle, the
  bridge sweep, the bridge watch turning to a contact on the starboard beam (world-space
  direction through the socket and boat transforms) and scanning again once it is lost, the
  watch officer scanning his outboard beam and turning back to rest the short way
  (`the_watch_officer_scans_outboard`), a man walking from seat to seat and out (`walk`), the walking clip faded in and out with the man facing his path and turning back (`walking_men_play_the_walk_clip_and_face_the_path`), the eye's gaze within its
  limits (`eyes`), masked morph frames, blinks and mouth shapes on a face, lip-sync keys and
  the loudness envelope, `Camera on` never taken, torpedo outcomes, the surfaced shake standing in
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
  (`morph`); deck-figure replay drawn always or only now, head tracks, the wave order
  starting a wave drawn always or only now (`deck_crew`); tower figure names
  (`tower_crew`);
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
- Real data (`real_anim`, `#[ignore]`): every clip of stock/OAE/GWX loads and samples finite
  (427 / 576 / 504 clips), pivot rule and first keys vs rest, every unit's bindings pose
  finitely and start at rest, the VIIC deck gun turns 180° about the vertical at half its
  traverse clip. Counts: `anm.md`, "OpenSH reader check".

## Not yet

- Kind-0 scalar tracks on lights (bound by no `AnimationObject`).
- Morph motion vectors (TAA); morphs on the CPU without compute shaders.
- `MngExtAnim` semantics; crews of other boats; the graphs' `IsWatchActive` and timer
  conditions.
- Decorations on the rank patches (the rosters give none).
