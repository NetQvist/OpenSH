# Rendering: animation, crew figures (`opensh_assets::crew`)

Part of [animation.md](animation.md) (node clips, sampling, vertex morphs).

A figure is assembled from the crew data: the body mesh, a head at the body's `01_DMY_Head`, headgear at `01_DMY_Helmet`
(the officer's cap or the sailor's sidecap; the headset instead at the radio and sonar
posts), binoculars at `DMY_Binocular01` / `DMY_HBinocular01` when the station's clip uses
them. Skins by index: the body's untextured materials take the set's
`0n_<OFF|POS>_Body01_D` (index wrapped to the skins present), the neck (`Gat`) the head's
skin, the rank patches (`Rank_Deco`) the rank atlas `Rank_Deco_ND`; heads and caps their
folder's `_D` texture. The crew materials' `selfillu` bump maps stay out of baked
lighting, including the tint `ModelBuilder` gives a light-mapped material on a mesh
without the map's UVs. Clips are bound without the rest correction of "Loading and
binding": a crew clip's transform tracks rest at the clip's first pose, not at the body
file's T-pose sockets.

### Surface shading

`FigureModel::normal_maps` follows material order. The selected body skin's
folder supplies its shared `_B` map, the head folder supplies the face and neck,
and headgear uses its own folder. A referenced bump map is the fallback.
Rank patches and binoculars keep their own materials. Missing maps leave
the ordinary shader path available. The texture cache distinguishes linear
normals from sRGB colours. The maps use the secondary material slot in place
of a light map, with mip filtering and the diffuse UVs.

`forward.wgsl` builds the tangent frame from the posed surface and texture
coordinates. The authored relief works independently of the optional relief
derived from colour, fades from 10 to 35 m, and falls back to the mesh normal
on degenerate UVs. The head uses softer relief and a small energy-normalised
diffuse wrap. Clothing keeps broader highlights even when wet. These fits
apply per material, so a body texture that includes hands shares its cloth
response there. Test coverage includes `real_crew_rosters_assemble`.

| Type | Meaning |
|------|---------|
| `CrewLook { set, head, body, skin, helmet, grade, qualification }` | One man's look (from a roster section, `default_for`, or `default_from` the roster: an empty station takes the look of a rostered man of its kind, so the set's headgear shows; `Grad` 0–8 and `Qualification0` pick the rank patches). |
| `RosterMan`, `roster`, `read_roster`, `roster_label`, `roster_path` | The crew configs (`Cfg/crew_config_<II/VII/IX/XXI>_<n>.cfg`): type (0 sailor, 1 petty officer, 2 officer), compartment, look. Names are never read. |
| `Station` | What a socket is for (`Chief`, `HelmAft`, `HelmFore`, `Navigator`, `Pump`, `Weapons`, `Radio`, `Sonar`, `Lookout`, `WatchOfficer`, `DeckGun`, `Flak`), its compartment and whether an officer stands there. |
| `CrewSocket { node, name, station, alternate, graph, clip }` | A `DMY_Soclu_*` node of a model (`Model::crew_sockets`, filled while building any model): its state graph or `ExtAnimCtl` clip. `alternate`: a second set at the same places (`POSR_*`, `UZOR`), never manned. |
| `assign(sockets, roster, fill)` | Which man stands where: officers by rank first, then men of the socket's compartment; `fill` sockets nobody is rostered for get a default look. |
| `BodyMorph`, `BodyRest`, `BodyFrame`, `BakedClip` | The body's vertex morph decoded (dense or masked frames, i16 × scale + offset) and baked at 12 frames/s (at most 64 frames) as the stored positions quantised to 16 bits over the clip's bounds; `BodyRest` maps them onto the built body mesh and recomputes the normals (`mesh_for`). |
| `graph::StateGraph`, `GraphRunner` | A station's `StateMachineClass` decoded and run: event branches every update, polled branches when the queued clips have played, branches without clips followed at once (at most 16 a step). `reachable_clips` gives the clips of branches the runner can take (unmodelled conditions left out): those are baked. `UboatState InHarbor` / `InHarborNeutral` hold as long as the boat is in that port (the graphs loop their harbour clips through them); the other `UboatState` branches fire once when the state begins. |
| `CrewCues { state, orders, shock, collision, speaking, outcome, moods, watched, men }` | What the crew reacts to: `UboatState` (`BoatState`, with `ReadyForShakeSurface`), acknowledged orders under the graphs' names (`Order X`, groups `AnyManeuver`, …, rudder value for `OrderPositiveVal/NegativeVal`), a shock strength for `OnHitGreaterThan`, a collision, who speaks (`IsTalking`, `HasExtMsg`, the mouth), the boat's torpedo hitting or missing (`AttackOutcome`: `UboatState Hunter_Success` / `Hunter_Failed`), the men's fatigue and morale per compartment (`CompartmentMood`), the contact the bridge watch looks at (`Sighting`: its bearing from the bow now and whether it flies; for `IsContactTarget` and `RotateToTarget`), the living men per compartment (`men`: which seats are manned). Orders, shock, collision and outcome are events: one update; the boat's state, the watched contact and the rest are states. |
| `Camera on` / `off`, `EyeballSetTarget CrtCamera` | The camera never feeds the crew (rule: the camera does not affect the world; `instructions/code-conventions.md`): `Camera on` never holds and `Camera off` always does, so no man turns to the player's eye; `EyeballSetTarget` (whose only target in the data is the player's eye) is ignored and the eyes look ahead. |
| `eyes::EyeBall` | The heads' `EyeBall` controllers (one per eye node: up and down 7°, sideways 18°, 0.4 s from target to target, read as degrees and seconds, Likely) and the aim of an eye at a target within them (`gaze_to`, `clamp`, `turned`); nothing aims the eyes now (no game target). |
| `GraphRunner::watch`, `Station::watch`, `Watch::facing`, `CrewSet::face_watch` | The bridge watch and contacts (below, "Bridge watch"). Each lookout and the watch officer has a sector: centred on the way his socket faces at rest (`Watch::facing`: the socket's −Y in the host model, read from the data; without the transforms by the socket's name: `POS_NE` the bow, `SE` the starboard beam, `SW` the stern, `NW` the port beam), ±45° for a lookout (`LOOKOUT_SECTOR_HALF_DEGREES`), all round for the watch officer; `Watch::scan` centres the scanning sweep (0 for a lookout, the officer's outboard beam: `Watch::outboard`, below). `IsContactTarget` holds while there is a watched contact (argument `0`: a ship, `1`: an aircraft, none: any); `RotateToTarget` turns the man toward it as far as his sector allows (`Watch::turn_to`, `Sweep::Target`) and keeps following its bearing. |
| `walk::Walk`, `walk::Stride`, `CrewSet::manned`, `CrewSet::walk` | Men walking between stations. `manned` gives each figure a seat while its compartment has living men (in figure order, as many as there are men; no figures in the data's crew: every seat). A man leaving a seat while another seat of the set is taken walks over to that seat and becomes its man; others come from and go to the set's entry (the middle of its seats). Straight lines at 1.2 m/s (*guess*): the rooms and conning towers have no walk paths in the data. A walking man plays the walking clip `WALK_CLIP` (the deck-gun crew's `POS_88_mers1`, the data's only walks; a 2 s body morph walking in place, looped; no node tracks, so the head keeps its stored place on the standing body; its own arms stay out at the rest body's T-pose width, so `CrewKit::walk_clip` grafts on the upper body of `WALK_UPPER_CLIP`, the first frame of the chief's standing idle `Ch_s2_id_c1` with the arms hanging, *our choice*: `walk::graft` weighs each vertex by its rest height across the waist band `WALK_WAIST`, −0.05..0.15 m from the body's origin at the hips, smooth step, *our choice*, and moves the standing upper body each frame by the waist band's mean offset so it follows the walking hips), cross-faded in from his station pose and out into the station's clips when he arrives (the graph waits meanwhile), and turns to face the way he walks (`Stride`: the seat's rest transform from `face_watch` turns the host-space direction into a turn about the seat's up axis; 270°/s, *guess*), back to the seat's way at the end. Gun crews appear and go at once (they turn with their gun); at a gun station (F10, F11: `opensh::world::crew`) the crew of the mount looked from is hidden, and any man within 6 m in front of the camera (`GUN_VIEW_CLEAR`; our look: no crew in view at either station). The first update places everyone without walking, and so do the first cues that know the crew (`CrewTimeline`: until the game's state has the boat's crew, a mission's first frames, `men` is empty and every seat counts as manned). |
| `CrewSet::take_phrases` | The voice lines the graphs said (`PlayPhrase`): the game says the crowd lines (the planesman's cheer `Ono_Cheers04`, the packs' `Ono_Cheers01`; `GameAudio::say_crowd`, `documentation/game/sound.md`); the officers' lines there (`ChE_P_Crash_dive`, `WaO_K_Ship_spotted`) are left to the reports, which say them with their numbers. |
| `face::mood_expression`, `face::tired_lids` | The face from the men's mood: the graph's calm expression turns scared below morale 0.35; the lids hang from fatigue 0.3 up to 0.45 closed at full fatigue (*guesses*). |
| `face::FaceRig`, `FaceState` | A head's face morphs: expression with open/closed eyes (blinks at the head's `FacialExpression` timing), mouth shapes of the speech set; `mesh(state)` the posed face. |
| `lips::LipTable`, `mouth_at`, `envelope` | The lip-sync tables (`Phrases_Voice_<n>.dat`, folder from `Cfg/Localization.cfg`) as (time, shape) keys per phrase stem; the mouth between two shapes at a time. Without a phrase: a level from the voice line's loudness (`envelope`, `MouthPose::from_level`). |
| `ranks::RankTable` | `Ranks.ini`: the rank and qualification cells cut from the rank atlas into the patch texture the `Rank_Deco` material shows (officer, petty officer, seaman insignia by grade; the qualification; decorations are not given in the rosters). |
| `CrewKit` | Caches: parts, state graphs (`data/Library/*.dat` holding `StateMachineClass`), figures per (look, gear), baked clips, face rigs, rank textures. `crew_for(vfs, cache, model, roster, fill)` / `crew_on(.., sockets, ..)` give a `CrewSet`; `bytes()` its CPU memory. |
| `CrewFigure`, `CrewSet` | Per figure: socket, station, look, model, its clips, graph runner. `update(time, cues, value)` runs the graph (or loops the idle clips without a graph; a gun crew's clip at the gun's value; the loader's `…_fire` clip at the seconds since the shot), starts a clip whose tracks carry the start-from-current flag (most of the data's crew clips) from the pose the figure is in, running to its key 1 over the first key interval (`Pose::apply_from`; the body from its current shape to the frame of the morph's key 1; `starting_from_pose()`), and cross-fades 0.25 s into any other clip (node transforms by scale/rotation/translation, the body by its positions; `fading()`), turns the figure for the bridge sweep (`StartRotate`, ±45°, about the socket's up axis) and to a contact (`RotateToTarget`, 45°/s) and sets the face. `part_transforms()`, `body_pose()` / `body_mesh()`, `face_state()`, `facing(socket)` (the way he faces now, turn included). |

State graphs: a station's graph starts in its calm idle state and moves on the cues: the
command room's men turn to the speaker on an order and answer it, switch to their alarmed
idle when the boat is hunted (`Prey`), brace and stumble under depth charges
(`ReadyForShake`, `OnHitGreaterThan`), the planesmen and helmsman turn their wheels with the
rudder order's sign (nobody turns to the player's eye: the camera is no cue), the planesman cheers when the boat's torpedo hits and sags when it misses
(`Hunter_Success` / `Hunter_Failed`, with the cheer's voice), the chief crouches under fire while surfaced
(`ReadyForShakeSurface`; graphs without those states take it as `Prey`), and the talk states
are left by `TrueDebug` (read as `true`). Tired men play their clips up to 20 % slower
(`TIRED_PACE`, *guess*); their faces show fatigue and low morale (above). Chat (`PlayMsg`, `PlayExtMsg`) is not played; the
game's own speech system says the reports. The bridge watch turns to contacts ("Bridge
watch", below). Faces follow the graph's `FacialChangeSet` /
`LipsChangeSet`; a speaking man's mouth follows the lip-sync keys of the voice line, or its
loudness. Gun crews have no graph: their `ExtAnimCtl` clip on the socket (`POS_88_vert`,
`POS_AA_oriz`, ...) is set by the gun's elevation or bearing; the loader's firing cycle by
the gun's last shot.

## Bridge watch

The lookouts' graph (`POSWatch`) and the watch officer's (`UzoOfficer`) run as the data
has them; *our readings* fix what the data leaves open.

- **Scanning.** From the start state they sweep (`StartRotate 6,0`: 6°/s, *Likely*) back
  and forth over ±45° (`SWEEP_HALF_DEGREES`, *guess*) of their scanning heading
  (`CrewFigure::scan_yaw`): a lookout's own facing (every lookout's socket faces outboard
  from his post), the watch officer's outboard beam (`Watch::outboard`: the beam on the
  side of the centre line his socket stands; his socket itself faces inboard, toward the
  UZO and the captain's place, which his clips turn to; *our reading*: on the stock type
  VIIC his socket is to port facing starboard, so he stands at the port rail and scans the
  port beam). A man placed while
  scanning starts at his scanning heading; turns to rest and to a contact go the short way
  round. With the idle clip
  (`PosW_idle2`) and, at 0.04 per loop each, the random ones (`PosW_ev1..4`, `idle1`,
  `idle3`), the fidgets stopping the sweep while they play (`StopRotate`).
- **A contact.** The watched contact is the last contact the player's boat gained
  (`ContactGained`; ships, boats and aircraft, not torpedoes) until it is lost
  (`ContactLost`, gone or dead) — `CueTracker::on_contacts` in
  `opensh/src/world/crew/cues.rs`, its bearing taken each frame from the snapshot. While
  there is one, `IsContactTarget` holds: every man stops scanning, swings toward it at 45°/s
  (`TARGET_TURN_DEGREES`, *tuning*: a deliberate swing over a second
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
  nobody turns (*our choice*; the watch officer's harbour states do carry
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
  (`BRIDGE_NEAR`). All *our choices*, for the intended stock bridge view (the UZO
  clear in the middle, the watch officer at the left edge, 32° off the line). On the
  stock type VIIC every man stays drawn at F4; the type II towers' bow lookout or officer
  (stock IID: the officer 7° off, 0.5 m ahead) and the mods' bow lookouts close at the
  player's shoulder are left out there. To see the horizon over the watch, the
  plain bridge eye rises smoothly when looking off the bow (`game/rendering.md`,
  Cameras). The horizontal post test stays the same throughout the turn.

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
