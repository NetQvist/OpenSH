# Rendering: interiors, props

## Interiors

Code: `opensh-assets/src/interior.rs` (loading a room, dials, pendulums, eyes; unit tests),
`opensh-render/src/interior.rs` (`InteriorView`, `InteriorCamera`, `InteriorFrame`), the
interior branch of `encode_frame` and `forward.wgsl` (emissive, room fog, darker indoor
reflections). A room is its own scene with its own
camera; the game shows it instead of the outdoor scene.

```rust
// Once per room (boat type and room from the player's boat and station):
let room = Interior::load(&vfs, &mut cache, "7", Room::Command)?;
let (mut view, scene) = InteriorView::new(room);
let uploaded = renderer.upload_scene(&scene)?;
let mut instances = uploaded.instances.clone();
let mut cam = InteriorCamera::new(view.interior().default_eye().unwrap_or(0));
// Every frame:
cam.look(-dx * sens, -dy * sens, &view.interior().eyes[cam.eye]);   // mouse look
cam.zoom_by(wheel_factor);
let p = view.prepare(&InteriorInput { state: &gauges, hull: HullAttitude { roll, pitch },
    camera: &cam, night, dt, light_level: 1.0 }, &mut instances);
renderer.set_interior(Some(&p.frame()));
renderer.render(&FrameDesc { camera: p.camera, lighting: p.lighting,
    instances: &instances, delta_time: Some(dt) }, ...);
// Leaving the interior: renderer.set_interior(None) and the outdoor frame again.
```

- `InteriorState`: depth, speed, revolutions, rudder, planes, course, telegraphs (the data's
  steps 0..10), battery, air, CO2, fuel, water under the keel, clock, tube switches, the
  indicator bulbs' states and cracked glass (`lamps`, `glass_cracked`;
  `state-materials.md`); `by_type`
  and `by_name` set any other dial (torpedo computer). `Dial::display_for` maps a value as
  the data says (clamped, or wrapped for full-turn dials).
- Hull: the room turns about its origin (the first fixed eye) with roll (positive heels to
  starboard) and pitch (positive bow up), and the camera's eye rides along: a fixed pivot,
  so the room and its crew stand where the hull puts them wherever the camera is; `InteriorCamera::hull_follow` (0.3) is how much the head follows, so
  the room sways on screen; a camera whose library chain carries a mechanical pendulum
  follows in full and hangs from it instead, and every camera takes the jolts' kicks
  (`InteriorCamera::swing`; `game/rendering.md`, "Cameras").
- Hanging items (`obj_Pendulum`, `InteriorPose`): each a damped pendulum about its node's
  origin, pulled towards the way gravity less the hull's acceleration points in the room.
  Stiffness 9.81 × k / L (L the item's length from its mesh, k drawn from 1 to 2 by its
  node, `stiffness_factor`, so items do not swing in step), damping ratio 0.016
  (`PENDULUM_DAMPING`): they keep swinging for tens of seconds after a shock or a turn
  (*reference*). The pull: the hull's attitude (`record_hull`, every frame), its linear
  acceleration from the simulation's positions and heading (`record_motion`, every
  snapshot: the velocity change between records, in the hull's level frame, held until the
  next record; surge, turns and wave heave), and the blasts (`record_blast`: a shock near the
  boat, `opensh::interior::blast_push`, pushes for 0.1 s at shock / 100 of 1 g, sideways in
  a direction drawn from its time, *ours*); the acceleration and the pushes together capped
  at 1 g (`MAX_FORCING_G`, *reference*). The items step on a fixed lattice of game time
  (1/120 s) over the records, shown or not: a room not shown does no pendulum steps, and
  when shown its items are swung over the recorded motion, from rest `InteriorPose::memory`
  before at most. The memory is set from the room's slowest item: by then its largest swing
  (45°, a push of 1 g) has died down below 0.1° (between 30 s and 10 min; a 1 m item with k = 1 about
  2 minutes, *ours*), so the swing does not visibly depend on whether the room
  was shown before. Unit tests (`opensh-assets` `interior::tests`): a 1 m lamp tipped 10°
  falls below 1° after ln 10 / (0.016 ω), ω = √(9.81 k) (33–46 s for k 2–1); a hull gaining a
  third of a g leans an item aft by atan ⅓; a 5 g blast swings an item as far as a 1 g
  one; the forced swing is the same shown all along, twice or only at the end.
- Props (`Interior::props`; "Props", below): the packs' command rooms move their telegraph
  handles, gramophone record, the sound man's periscope well (the IX's in her conning
  tower) and (OAE) the trim handle by their own state graphs; the hatches are fittings (`InteriorState::hatches`).
- Eyes: `Interior::eyes` with the library camera's field of view (`AngularAngle` 75° read
  as the vertical field at every aspect, Hor+: about 91° across at 4:3, 106° at 16:9,
  127° at 21:9), yaw and pitch limits and links; `switch_to(eye)` moves between
  them (`eye_by_camera(3)` is the forward command room view). Near plane 0.05 m.
- Light (the intended command-room look):
  - Walls and fittings: base texture × (light map + `InteriorLook::fill` 0.01) × ambient,
    ambient = the room's day or night colour × intensity × `InteriorLook::ambient` (2.2, about
    1 by day). The light map carries the lamps' light; the small fill keeps the corners the
    maps leave black from going pure black. Light maps are sampled at mip level 0 (their
    atlases of patches on black would bleed black into the patches at a distance).
  - Exposure: fixed indoors (`InteriorLook::exposure` 0.85, no auto-exposure), so texture ×
    light map reaches the screen about as stored; a dark corner stays
    dark and the red night room dark red.
  - Tone curve: neutral indoors (linear up to 0.7 on the brightest channel, then a soft
    shoulder that fades to white; `tonemap.wgsl` `neutral`). The outdoor ACES fit crushed the
    dim rooms and about doubled their saturation (the "weird colours").
  - Fog: linear from the data's near to far distance (CR −2 to 10 m), up to 100 %
    (`fog_max`), in the data's colour as stored on screen (`fog_level` = 1 / exposure),
    tinted and dimmed with the room light. It gives the intended grey-blue haze and its
    lifted shadows.
  - Lamps: point lights at the lamps (nearest 64, `InteriorLook::lamp`; every lamp reaches the whole room, `lighting.md`, "Point lights") add highlights.
    Surfaces with baked light maps already contain diffuse lamplight. Opaque and
    cutout materials without maps, including the moving crew, receive directional
    diffuse light from each lamp at 3 × the highlight intensity (our fit for the
    room's ambient level). The material uniform `params.w` distinguishes a
    baked map (1) from crew relief (2 for clothing and gear, 3 for heads).
    Each lamp draws the glow its
    `Halo_*` node's particle generator gives (`Lamp::glow`, `GlowSprite::of_generator`): one
    sprite per bitmap, largest first, in the bitmap's size (× the generator's `SizeScale`;
    stock 1.52, 0.38 and 0.11 m), colour (`ffc291`, `ffffdd`, `ffffff`) × opacity (above 1
    for the core: the data's 1.3 and 2.5) × `HALO_DATA_GAIN` (1, *our fit*) and texture (the
    material library's `int_halo`, a grey radial glow: white with its grey decoded to linear
    as coverage), blended, turned to the eye and set 0.2 m towards it (each next sprite 1 cm
    nearer) so the cage does not cut it. Textures and materials are shared across lamps of
    a room. A lamp without a generator keeps OpenSH's own glow
    (`InteriorLook::halo_size` 0.45 m, warm 2700 K tint, procedural radial texture). The
    glow scales with the level's square root like before. Lamp glass is emissive at 6 × the
    room colour. Cost: a few more draws per room (stock CR at night 78 -> 83), no measurable
    frame time.
  - Crew: the figures have no light maps; their materials are scaled to 4 × the grey of the
    room's mean baked level (`light_crew_like_room`), so they sit in the room's light rather
    than in the full ambient.
  - Room fog colour and glows are tinted by the room colour.
- Light maps need the mesh's light-map UVs (the renderer otherwise samples them with uv0,
  which smears the atlas over the part). `ModelBuilder` gives a mesh without the map's UV
  channel a variant of each light-mapped material: no light map, the base colour scaled by
  the map's mean level where the file's other meshes place it (their faces drawn with the
  material, a face index past a node's list counted by the slot it wraps to; regression
  test `real_interior_light_map_uvs`).
  `PreparedInterior::exposure_compensation_ev` (−1 EV) is the auto-exposure compensation
  used indoors only when `InteriorLook::exposure` is `None`.
- Night: the stock night colour is red; the whole room turns red and darker (the red
  channel stays as by day, the fixed exposure does not brighten it).
- Zoom: the wheel (`Cam_wheel_zoom`, 1.1 per notch) and Tab (`Cam_zoom_cycle`, steps
  1, 1.75, 3) narrow the view without moving the eye; zoom 1 (the eye's own field) is the
  widest, 3 the narrowest, which brings a gauge across the room up readable and stays short
  of the periscope's and binoculars' magnifications (`InteriorCamera::{MIN,MAX}_ZOOM`,
  `ZOOM_STEPS`, our choice: the data gives the room cameras no zoom levels).
- Free camera (`InteriorCamera::free`, Shift+F2 in the game): an eye position in room
  space instead of an eye point, looking all round (pitch to ±89°, the eye's limits do not
  apply), `free_axes` give the view's forward, right and up for moving it; its field is the
  room's library free camera's (found by its dummy's name, `Room::free_camera_name`, e.g.
  `FreeConningTower`; `Interior::free_camera`, `FreeCamera`: `FreeMove` speeds,
  run factors, `MaxAngle`); it hides no crew. `FreeCamera::start(eye)` puts it on an eye's
  dummy (`Eye::mount`). `RoomCollider::of(room)` (the room's triangles at rest, glows left
  out, in a 0.5 m grid; 262k triangles in about 20 ms) keeps a sphere clear of the room:
  `slide(from, to, radius)` moves in steps of half the radius, sliding along walls axis by
  axis, never closer than it started, inside the room's box.
- Reference views at the command room's main eye: camera 3 turned by about −12° (forward,
  the planesmen), +52° (the telegraph wall) and 168° (the chart table), unzoomed.

Cost (RTX 4090, 1024×768, 4× MSAA): stock type-7 command room 233 draw calls, 262k triangles,
about 2–10 ms per frame with readback, CPU record 0.3–1 ms, `prepare` under 0.05 ms; the mods'
merged command rooms 730 draw calls, 550k–620k triangles, 2 ms per frame. Loading a room
0.3–1.6 s (the textures), upload 0.1–0.5 s.

Viewer: `--interior <type> [--room cr|ct|rr] [--night] [--eye <index or name>]
[--look-yaw deg] [--look-pitch deg] [--zoom f] [--roll deg] [--hull-pitch deg] [--depth m]
[--lamp variable=state …] [--cracked-glass] --screenshot <file>` (headless only; bulbs and
glass: `state-materials.md`).

Crew: `InteriorView::with_crew(room, crew)` (a `CrewSet` from
`CrewKit::crew_for(vfs, cache, &room.model, &roster, |s| s.station.interior())`) puts a
figure at every station socket of the room; after the upload `view.bind(&uploaded)` (also binds the switched parts' materials).
`record(time, cues, hull)`, every frame for every loaded room shown or not
(`opensh::interior::Interiors::record`), records what the crew reacts to (`CrewCues`: the
boat's state, orders, shocks, who speaks, the living men per compartment) and the hull's
attitude; `record_motion(time, position, heading)` the hull's place from each snapshot
(`Interiors::record_motion`) and `record_blast(time, push)` a shock's push (from
`CrewCues::shock` in `Interiors::record`); cheap, no animation. `prepare` (with the game `time`, only for the room drawn)
brings the room up to the game's time: the hanging items, and the crew from the recorded
cues (`opensh_assets::crew::CrewTimeline::catch_up`: the seats the crew page fills manned,
men walking between seats and to and from the middle of the room, `CrewSet::walk`, the
state graphs; `documentation/rendering/animation-crew.md`, "Crew figures"), then poses the crew
and places it, hiding the figures away from their seats and those whose socket the current
eye's camera lists in the room's `HideObj` (the player's own place): the camera decides
which men are drawn, never a pose or a place. `work()` counts the animation work done (crew
ticks and poses, pendulum steps);
`take_crew_phrases()` hands over the lines the graphs said (`PlayPhrase`: the cheer);
`flush_crew(renderer)` after `prepare` writes the posed bodies and faces. Instancing:
`opensh-render::import::CrewInstances` adds each figure's parts as instances and gives every
figure its own body mesh and face mesh (`SceneImporter::add_mesh_unshared`, meshes only);
each frame `update` writes the figure's transforms and points the body and head instances at
those meshes (no new `DrawInstance` fields; hidden figures are scaled to nothing), `flush`
rewrites them when the pose (baked frame, cross-fade weight) or the face changed (same
vertex count, `queue.write_buffer` into the mesh's range of the shared vertex buffer, bounds
updated; `mesh_pool.rs`). Each
of a figure's meshes keeps its submeshes' vertex order from the upload (per scene vertex
its vertex in the built mesh, as `submesh_data` compacts it), so a write gathers the posed
positions and normals (`BodyPose::posed`, without building a whole mesh) and the rest
body's uvs straight into one reused vertex list, the bytes and bounds `write_mesh` would
write (test `kept_vertex_order_writes_what_compacting_writes`); before, each write built
the posed mesh, cloned the rest's indices and uvs and compacted every submesh again
through a hash map (on the bridge at night about 1.0–1.5 ms a frame for 4–5 bodies, now
about 0.5 ms; `rendering/frame-cost.md`). Figures of the same look share the other meshes and textures (the
`CrewKit` caches) (`documentation/rendering/animation-crew.md`, "Crew figures"). Viewer:
`--interior 7 --crew [--crew-time s] [--crew-cue alarm|shake|order|speak|fire]`.
Outdoors the game draws the player boat's bridge watch and gun crews the same way
(`opensh/src/world/crew.rs`, `Crews::draw_player` after the world's draw list in the window
and the headless still); viewer `--unit <boat> --crew`.

Textures: a material that names a texture another material of the same file embeds uses
that embedded copy before the low-resolution texture folder (`TextureLibrary::resolve_with_file_copy`):
the stock rooms embed their textures and light maps at 512×512 once and name them again
from other materials, while the folder holds 256×256 copies (gauge legends were blurred).

Not yet: the glow's `LocalMovement` and `DepthTest false` (drawn depth-tested, set towards the
eye instead), the glow's exact size unit (the intended glow looks tighter than the 1.52 m
outer sprite's tail) and drawing the damage generators' particles ("Damage reactions"). The
rooms' camera sway and free cameras exist (`game/interiors.md`).

## Damage reactions

The rooms answer the boat's damage with the effect graphs their `.sim` names
(`StateMachineWrapper.GraphName`; stock, OAE and GWX alike: only the command rooms have
them) and the `$Gen` generators of their `.dat`.

- **Loading** (`opensh-assets` `interior/build.rs`, `Interior::reactions`, `RoomReactions`):
  the graphs found by name among the library's state graphs (`AssetCache::state_graph`:
  `Graph_$Gen_Aburi`, `Graph_$Gen_Sigurante`, `Graph_$Gen_Flansha_01..03`,
  `Graph_$Gen_CutieElectrica`, `HitPointsAll`, `GraphLight_Dial`); the nodes named `$Gen…`
  (at most 30, `MAX_ROOM_GENERATORS`, *reference*) with the `ParticleGenerator`s on them and
  their children (`RoomGenerator`, `RoomEmitter`: name, room-space position, the generator's
  record); the `InteriorEffectsManager` categories as generator indices (the stock command
  rooms: the gauge-glass shards, then the three flanges) and `TotalToPlay`.
- **Cues and commands** (`opensh-assets` `crew::graph::RoomCue`, `RoomCommand`): damage on a
  named part (`HasDamageOn` / `NoDamageOn`), water in a named compartment or anywhere
  (`HasFloodIn` / `NoFloodIn`, `HasFlood` / `NoFlood`), the hull at or under p % of its hit
  points (`HullIntegrity p`: share left ≤ p / 100), hull hit points lost since the previous
  tick (`HitPointsLostGreaterThan n`, `OnHitGreaterThan n`), a jolt (`OnCollision`), a
  timer run out (`TimerElapsed`, which clears it); start and stop a generator, start a
  timer (`StartTimer name,seconds`), play a flicker pattern (`PlayLightEffect`), play random
  generators (`PlayRandomEffects n0,n1,…`).
- **Inputs** (`opensh_present::room_effects::ReactionLog`, one per boat, fed by
  `opensh::interior::Interiors::on_events` from each publish): the player view's
  compartments (damaged: structure damage above 0; flooded: water above 0.1 %,
  `FLOOD_MIN`), the damage page's equipment and the systems (damaged below full health),
  the hull's share (`BoatDamageView::hull`) and full hit points
  (`PlayerView::hull_hit_points`); the jolts: a collision with another hull or a grounding
  that did damage (`SimEventKind::SeabedContact` with `damaged`), counted at most once per
  3 s (`JOLT_REPEAT_S`). The graphs' part names match the damage model's word by word
  (`Command_Room` the `CommandRoom`, `Engines_Room` both engine rooms, `Batteries` both
  batteries and the battery system, `Compressor` the compressor). The samples are kept where
  they change.
- **Rules** (`RoomEffects`, one per loaded room): each graph compiled against the room's
  generators; per graph its state, its own timers and the generators it holds. Each tick of
  a fixed 0.1 s lattice of game time (`REACTION_TICK`, the crew's), every graph's timers
  count down a tick, then the first branch of its state whose cue holds runs its actions and
  moves it on (one branch per graph per tick). A generator runs while any graph holds it
  or a random pick plays it, so one graph's stop never ends another's effect (the hull
  graph's 5 s burst stops the steam it started, not the compressor's). A random pick draws
  `n_i` generators of category `i` without replacement, at most `TotalToPlay` (0 in every
  set: 10, `DEFAULT_TOTAL_TO_PLAY`, *reference*), each for 3 s (`RANDOM_BURST_S`). A
  flicker pattern starts only when none plays: drawn at random among the room's
  `LightEffect` patterns, each step's `Value` held for its `Time`, the light back to 1 after
  the last step (`RoomEffects::light_level`; the game passes it as `InteriorInput::light_level`,
  which scales the room light, the lamps' point lights and their glows).
- **Same shown or not**: every loaded room runs its rules on each publish whether drawn or
  not, and a room loaded later replays the boat's log from its first tick (ticks where
  nothing can change are skipped), so the generators and the flicker at a game time do not
  depend on what the player looked at. Draws come from the run's seed
  (`PlayerView::seed`) and the tick. A load, another run or another boat starts the log and
  the rules over.
- **Crew**: while the rooms follow the boat, the rooms' crews take the reactions' jolts as
  their collision cue (`OnCollision`: the stumble), so a hard grounding shakes them too and a
  grinding hull at most once per 3 s.
- Fixed behaviour: a flood cue tests the compartment's water, never its damage (a flooded
  but undamaged engine room keeps its flange leaking until the water is gone); collisions,
  hard groundings and any flooding start the reactions (fuse sparks, the flange spray, the
  stumble).
- In the data: compressor damage steams (`$Gen_Aburi`) until repaired; a jolt sparks the
  fuse panel for 3 s (`$Gen_Sigurante`) and sprays the third flange for 5 s; any flood sprays
  it until the water is gone; command-room damage leaks the first flange, engine-room water
  the second; command-room or battery damage sparks the electric box for 1 s; each 10 % of
  hull lost restarts a 5 s burst of box sparks and steam and a 3 s flange spray (50 %: the
  first flange 5 s and the fuses 3 s); hull hit points lost above 1 in a tick flicker the
  lamps and play one glass shard and one flange.
- Not yet: the generators' particles are not drawn (interior frames draw no particle
  effects); `RoomEffects::active` and `Interiors::room_effects` give the generators running.
- Unit tests (`opensh-present` `room_effects::tests`): a hull drop to 85 % starts the 5 s and
  3 s bursts at 10.1 s and ends them at 15.1 s and 13.1 s whether the room ran all along or
  caught up later; flicker steps and restores; a flood cue follows the water, not the damage;
  a collision and a grounding start the sparks at most once per repeat limit, a gentle
  bottoming not; a timer cue that clears its timer is no quiet tick (the skipped ticks
  change nothing); (`opensh-assets` `crew::graph::runner::room_cue_tests`) the cues and
  commands read from branches.

## Flood water

**An enhancement of OpenSH's own**. Keep it; it is switched by the graphics option `FloodWater`
(on by default, saved with the other `[Video]` keys; `game/settings.md`). It changes nothing
the player can know or do: it shows only the flooding the damage screen already reports.

- **Source** (`opensh_present::room_flood`): the room's compartment row of the damage screen
  (`opensh_sim::damage::CompartmentView`): the control room is `CommandRoom`, the radio room
  `CommunicationsRoom`; the share of its floodable volume and its leak mark. The conning
  tower is no compartment of the simulation and never floods (`Flotability` 0).
  Never more water than that share: the game passes it as `InteriorInput::flood`
  (`RoomFlood`; the option off passes a dry room, `Interiors::set_flood_water`).
- **Level** (`interior/flood.rs`, `RoomShape`): the compartment's section is a circle whose
  top is the ceiling over the room's first eye and whose bottom lies a quarter of its
  diameter under the floor there (`FLOOR_SHARE`, both from the room's triangles by a vertical
  line through the eye). The share fills that circle from the bottom (a circular segment's
  area inverted), so the first fifth of the water stays in the bilge under the floor plates
  and the surface reaches the ceiling only when the compartment is full.
- **Surface**: a plane through the level at the middle of the room's box, level in the world
  while the room tilts with the hull. It sloshes after the hull's roll and pitch: a damped
  oscillator per axis whose rest is the world's level (`Slosh`), at the first sloshing mode's
  frequency of the room's length and width at the water's depth (`ω² = g k tanh(k h)`,
  `k = π / L`), damping 0.06, 0.6 of the lag shown; stepped on a 1/60 s lattice of game time
  over the hull's recorded attitude (recorded every frame by `InteriorView::record`, like the
  hanging items), so it is the same at a game time whatever was shown before.
- **Drops** while water comes in: six places on the ceiling along the room's middle
  (hashed; their ceiling and floor found by vertical lines through the room's triangles),
  each dripping every 0.8–2.2 s: a bead grows on the ceiling, falls under gravity to the
  water (or the floor) and leaves a ring on the water for 1.6 s. A function of the game time.
- **Lamps**: a lamp within 0.5 m over the water flickers (12 steps a second, hashed by lamp
  and step, more often the nearer the water), a lamp under it is out; its point light and
  its glow follow, and the room's light (the light maps carry the lamps' light) falls with
  the lamps' mean to at least 0.35 of itself.
- **Drawing** (`pass/room_water.rs`, `shaders/room_water.wgsl`; `frame.md`, pass 4d): a
  full-screen pass over the resolved HDR image of an interior frame. Each pixel's scene point
  comes back from the depth; the ray to it is cut by the plane. From above: the surface
  (ripples running at the deep-water speed of their length, the drops' rings) reflects the
  room's light (Fresnel of water) and the lamps (GGX, roughness 0.08), and the water's body
  (extinction 1.1 / 1.0 / 1.4 per metre, in-scatter 0.30 / 0.34 / 0.24 of the room's light,
  a tenth of the lamps' direct light) hides what lies under it by the way through it. The
  room's light on the water is its ambient times the light maps' mean level times 2
  (`WATER_LIGHT`, the lit middle of the room, as the crew). Surfaces up to 0.15 m above the
  water show wet (darker by up to 0.45, a lamp sheen). With the eye under the water: the
  view fogged to the surface or the scene point, the surface from below mirroring past the
  critical angle. The falling drops are small stretched beads on the ray. Values: *our
  choices*, `open-values/rendering-effects-crew.md`.
- **Cost** (RTX 4090, 1920×1080, eight lamps, six drops): 0.076 ms of GPU time in the
  effects slot (`gpu_timer`); none outside the rooms, with a dry room or with the option off
  (the pass is not recorded); `prepare` 0.02 ms more on a flooded room. The room's shape is
  found once when the room is built (a vertical line through its triangles per place).
- Viewer: `--interior <type> --flood <share> [--leaking]` (the room's compartment flooded
  to that share, drops falling). Test: `gpu_room_water` (the floor hidden, the lamp
  mirrored, the walls above untouched, the option off draws nothing).

## Props

Every node with a state graph that is not a crew station, a crew figure or a fitting
(`moving-parts.md`, "Fittings") moves by its own graph: the packs' command rooms'
telegraph handles, gramophone record, the sound man's periscope well (the IX's in her
conning tower) and OAE's trim handle. Stock has none.

- **Rigs** (`opensh_assets::fittings::prop_rigs`, `PropRig`): a node of `Model::graphs`
  whose graph is not a crew station's (its node is a crew socket), not a crew figure's (its
  clips morph a body: the deck crew, the gun crews) and not a fitting's
  (`FittingPart::of_graph`, which the simulation moves), with the clips its graph names
  that bind by node name in the node's subtree. What the graph does is the data's: no
  graph or clip name is listed in the code. A node takes the rest correction of the first
  clip in the graph that moves it (the graph starts at the stored pose).
- **Runner** (`PropRunner`, `rendering/animation-crew.md`): one per prop, its own state,
  on the cue stream the crew's stations get (acknowledged orders under the graphs' names,
  the boat's state) plus the gramophone's play and stop (`Gramophone_play` when a record
  starts, `Gramophone_stop` when it falls silent: `opensh_gamesound::gramophone`). Orders
  take effect at the 20 Hz step at or before their time; a clip that runs out hands over
  at its exact end. An order the graph names (an `Order…` branch on it or its group) that
  comes while a clip plays and no branch takes is kept, the newest of its group, and
  offered once when the clip ends (*ours*: so a handle never stays on a step the orders
  have left). A prop shows the clip on it: playing, held at its end, or held where
  the graph's `StopAnim` stopped it. Tracks that start from the node's pose start where
  the clip before left it. Props play on the game clock at any time compression, also above
  `CharacterAnim`, where the crew beside them hold their clips' ends (*ours*). Seeds of random draws come from the node (*ours*). Not saved:
  a loaded game starts the props at their stored pose.
- **What the packs' graphs do** (read from their graphs): the telegraph handles play
  `EOT_5`, `EOT_4`, `EOT_3`, `EOT_2`, `EOT_1` on ahead flank, full, standard, one third and
  slow and `EOT_B1` .. `EOT_B4` on back slow, standard, full and emergency, and hold the
  last through all stop (their graph has no branch for it); an order that comes while a
  handle clip plays (the graph's playing state has no order branch) is taken when the clip
  ends (Runner, above). The
  periscope well plays `Peri_Up` on the sound man's order and `Peri_Down` on crash dive,
  dive, set depth or the sound man's end order; OAE's trim handle `TRG_Up` on dive, set
  depth, crash dive, snorkel or periscope depth and `TRG_Dn` on surface, emergency surface
  or abandon ship (a depth order while `TRG_Dn` plays stops it where it stands); the
  gramophone turns its record (`rotate_record`, looped) while it plays and stops it where
  it stands. The cue stream carries the telegraph, depth (`Set_depth`), crash dive,
  snorkel and surface orders, the gramophone and the officers' menu orders: opening an
  officer's menu (his portrait or key) gives the data's `Sonar_operator`,
  `Watch_officer`, ... under his order group, and closing it the same with `_end`
  (`world::crew::cues::officer_orders`; the groups *our reading*), so the sound man's menu
  raises the periscope well and its close lowers it. The depth orders come only as
  `Set_depth` and `Surface` (the graphs' `Dive`, `Periscope_depth` and `Emergency_surface`
  branches are not taken; their `Set_depth` and `Surface` branches move the same handles),
  and OpenSH has no abandon-ship order.
- **Pose**: the rooms (`InteriorPose::record_cues` every frame from `InteriorView::record`,
  shown or not; `InteriorPose::update` at the frame's time); the props' clips move nodes
  of their own, no dial's (the telegraphs' pointers stay dials set from the boat's state).
  A track that starts from the node's pose and follows no clip that moved the node starts
  at the stored pose. The playable boats' one prop, the packs' tower UZO graph (`UZO_Up`
  on the watch officer's menu order, which the cue stream carries), is found as a rig but not run
  on the exterior model: the boat's model has no prop runner yet.
- **Checked**: unit tests (`crew::graph::runner::prop_tests`: ahead flank, all stop, back
  slow, back standard pose `EOT_5` then `EOT_B2`; the gramophone's record stops where it
  stands; the same cues give the same prop at any frame rate; `fittings::tests`: a
  telegraph handle turns to its step, an order during a handle clip is taken when it ends;
  `world::crew::cues::tests`: the officers' menu orders); `real_fittings_props` (every room's graph node is a
  station, figure, fitting or prop; the packs' VII and IX command rooms bind all nine
  handle clips on both telegraphs and the record on three gramophone nodes, the VII
  command room and the IX conning tower the periscope well's clips, OAE's II, VII and IX
  command rooms the trim handle's on two nodes; stock none).
