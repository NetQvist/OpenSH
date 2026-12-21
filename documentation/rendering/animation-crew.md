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
| `CrewSocket { node, name, station, alternate, graph, clip, watch_man }` | A `DMY_Soclu_*` node of a model (`Model::crew_sockets`, filled while building any model): its state graph or `ExtAnimCtl` clip, and a bridge socket's `WatchMan` record (`WatchMan`: sector, start heading, own sweep speed, active flag). `alternate`: the bridge's storm set (`POSR_*`, `UZOR`, with their own graphs `POSWatchR`/`UZOR` and clips), manned in a storm ("Bridge watch", below). `post()` names the bridge post both sets share (`pos_ne`, `uzo`); `watch()` the man's `Watch`. |
| `assign(sockets, roster, fill)` | Which man stands where: officers by rank first, then men of the socket's compartment; `fill` sockets nobody is rostered for get a default look. A storm socket gets the look of its post's normal socket (the same man), none if that post is empty or either socket lacks its `WatchMan` record. |
| `BodyMorph`, `BodyRest`, `BodyFrame`, `BakedClip` | The body's vertex morph decoded (dense or masked frames, i16 × scale + offset) and baked at the morph's own key times (`BodyMorph::bake_times`: the clip's start, every key inside it and its end, the data's keys 0.04–0.24 s apart; however long the clip) as the stored positions quantised to 16 bits over the clip's bounds; a figure blends the two frames around its time linearly with the exact weight (the shake clips move parts of the body several metres a second between keys 0.04 s apart, so a rounded time would show; a moving figure's mesh is rewritten each frame), so the shown body is the morph itself within 5 mm (`BakedClip::stored_at`, `real_crew_bake_follows_the_morphs`); `BodyRest` maps them onto the built body mesh and recomputes the normals (`mesh_for`). |
| `graph::StateGraph`, `GraphRunner` | A station's `StateMachineClass` decoded and run: event branches every update, polled branches when the queued clips have played, branches without clips followed at once (at most 16 a step). `reachable_clips` gives the clips of branches the runner can take (unmodelled conditions left out): those are baked. `UboatState InHarbor` / `InHarborNeutral` hold as long as the boat is in that port (the graphs loop their harbour clips through them); the other `UboatState` branches fire once when the state begins. `StopAnim <clip>` stops that clip where it stands (`GraphOutput::stops`): the packs' gramophone and trim-handle graphs use it on the rooms' props (`interiors.md`, "Props"). |
| `graph::PropRunner`, `PropClip` | A prop's graph (a node's graph that is no crew station: `interiors.md`, "Props"), run on the same cues: the orders of an update take effect at the 20 Hz step at or before their time (`PROP_STEP`), a clip that runs out hands over to the next queued or to the graph's polled branches at its exact end, and with nothing playing the graph is polled each step. The prop shows the clip on it (`PropClip::at`): playing, held at its end, or where `StopAnim` stopped it. A function of the cue stream and its times, not of the frames; a time before the last starts it again from the graph's start. |
| `CrewCues { state, orders, shock, collision, speaking, outcome, moods, watched, men, quick, life }` | What the crew reacts to: `UboatState` (`BoatState`, with `ReadyForShakeSurface`), acknowledged orders under the graphs' names (`Order X`, groups `AnyManeuver`, …, rudder value for `OrderPositiveVal/NegativeVal`), a shock strength for `OnHitGreaterThan`, a collision, who speaks (`IsTalking`, `HasExtMsg`, the mouth), the boat's torpedo hitting or missing (`AttackOutcome`: `UboatState Hunter_Success` / `Hunter_Failed`), the men's fatigue and morale per compartment (`CompartmentMood`), the contact the bridge watch looks at (`Sighting`: its bearing from the bow now and whether it flies; for `IsContactTarget` and `RotateToTarget`), the living men per compartment (`men`: which seats are manned), the time compression above `CharacterAnim` (`quick`: "Above the character-animation compression", below), crew life (`life`: "Crew life", below). Orders, shock, collision and outcome are events: one update; the boat's state, the watched contact and the rest are states. |
| `Camera on` / `off`, `EyeballSetTarget` | The viewer attention ("Viewer attention", below): `Camera on` holds while the drawn view looks at the man, `Camera off` while it does not; `EyeballSetTarget CrtCamera` sends his eyes to the view, `EyeballSetTarget` without a target sends them ahead (`eyes::EyeTarget`). Never a recorded cue. |
| `eyes::EyeBall`, `eyes::Viewer`, `eyes::Attention`, `CrewSet::attend` | The heads' `EyeBall` controllers (one per eye node: up and down 7°, sideways 18°, 0.4 s from target to target, *data*, read as degrees and seconds, Likely) and the aim of an eye at a target within them (`gaze_to`, `clamp`, `turned`); the drawn view in a figure's socket space (`Viewer`), and per figure whether it looks at him and his eyes' gaze (`Attention`), set per drawn frame by `attend` ("Viewer attention", below). |
| `GraphRunner::watch`, `CrewSocket::watch`, `Watch`, `Watch::facing`, `CrewSet::face_watch` | The bridge watch and contacts (below, "Bridge watch"). Each lookout and the watch officer has his socket's `WatchMan` sector, start heading and own sweep speed, and a rest heading: the way his socket faces (`Watch::facing`: the socket's −Y in the host model, read from the data, set by `face_watch`). Headings are bearings from the bow, clockwise, in the conning tower's frame (`GraphRunner::heading`; the figure's turn is his heading from his rest heading). `IsContactTarget` holds while there is a watched contact (argument `0`: a ship, `1`: an aircraft, none: any); `RotateToTarget` turns the man to face it (`Sweep::Target`) and keeps following its bearing. `IsWatchActive`, `IsWatchNotActive` and `IsAtMargin` are answered from his watch (below). |
| `walk::Walk`, `walk::Stride`, `CrewSet::manned`, `CrewSet::walk` | Men walking between stations, with crew life ("Crew life", below; without it `CrewSet::tick` ends every walk at once, `walk::settle`). `manned` gives each figure a seat while its compartment has living men (in figure order, as many as there are men; no figures in the data's crew: every seat). A man leaving a seat while another seat of the set is taken walks over to that seat and becomes its man; others come from and go to the set's entry (the middle of its seats). Straight lines (the rooms and conning towers have no walk paths in the data) at the speed the walking clip's planted feet slide back at under the body (`walk::stride_speed`: the mean horizontal move of the body vertices within 3 cm of the clip's lowest point in two frames running, over those frames' time, *ours*; taken between 0.3 and 3 m/s), so the feet keep their place on the floor; the data's walking clip has no such stride (its feet never leave the floor: they shuffle in a 0.16 s cycle, in all three sets), so men walk at 1.2 m/s (`WALK_SPEED`, *guess*) and their feet slide. A walking man plays the walking clip `WALK_CLIP` (the deck-gun crew's `POS_88_mers1`, the data's only walks; a 2 s body morph walking in place, looped; no node tracks, so the head keeps its stored place on the standing body; its own arms stay out at the rest body's T-pose width, so `CrewKit::walk_clip` grafts on the upper body of `WALK_UPPER_CLIP`, the first frame of the chief's standing idle `Ch_s2_id_c1` with the arms hanging, *our choice*: `walk::graft` weighs each vertex by its rest height across the waist band `WALK_WAIST`, −0.05..0.15 m from the body's origin at the hips, smooth step, *our choice*, and moves the standing upper body each frame by the waist band's mean offset so it follows the walking hips), cross-faded in from his station pose and out into the station's clips when he arrives (the graph waits meanwhile), and turns to face the way he walks (`Stride`: the seat's rest transform from `face_watch` turns the host-space direction into a turn about the seat's up axis; 270°/s, *guess*), back to the seat's way at the end. Gun crews appear and go at once (they turn with their gun); at a gun station (F10, F11: `opensh::world::crew`) the crew of the mount looked from is hidden, and any man within 6 m in front of the camera (`GUN_VIEW_CLEAR`; our look: no crew in view at either station). The first update places everyone without walking, and so do the first cues that know the crew (`CrewTimeline`: until the game's state has the boat's crew, a mission's first frames, `men` is empty and every seat counts as manned). |
| `CrewSet::take_phrases` | The voice lines the graphs said (`PlayPhrase`): the game says the crowd lines (the planesman's cheer `Ono_Cheers04`, the packs' `Ono_Cheers01`; `GameAudio::say_crowd`, `documentation/game/sound.md`); the officers' lines there (`ChE_P_Crash_dive`, `WaO_K_Ship_spotted`) are left to the reports, which say them with their numbers. |
| `face::mood_expression`, `face::tired_lids` | With crew life only: the face from the men's mood: the graph's calm expression turns scared below morale 0.35; the lids hang from fatigue 0.3 up to 0.45 closed at full fatigue (*guesses*). |
| `face::FaceRig`, `FaceState` | A head's face morphs: expression with open/closed eyes (blinks at the head's `FacialExpression` timing), mouth shapes of the speech set; `mesh(state)` the posed face. |
| `lips::LipTable`, `mouth_at`, `envelope` | The lip-sync tables (`Phrases_Voice_<n>.dat`, folder from `Cfg/Localization.cfg`) as (time, shape) keys per phrase stem; the mouth between two shapes at a time. Without a phrase: a level from the voice line's loudness (`envelope`, `MouthPose::from_level`). |
| `ranks::RankTable` | `Ranks.ini`: the rank and qualification cells cut from the rank atlas into the patch texture the `Rank_Deco` material shows (officer, petty officer, seaman insignia by grade; the qualification; decorations are not given in the rosters). |
| `CrewKit` | Caches: parts, state graphs (`data/Library/*.dat` holding `StateMachineClass`), figures per (look, gear), baked clips, face rigs, rank textures. `crew_for(vfs, cache, model, roster, fill)` / `crew_on(.., sockets, ..)` give a `CrewSet`; `bytes()` its CPU memory. |
| `CrewFigure`, `CrewSet` | Per figure: socket, station, look, model, its clips, graph runner. `update(time, cues, value)` runs the graph (or loops the idle clips without a graph; a gun crew's clip at the gun's value; the loader's `…_fire` clip at the seconds since his gun's reload ended), starts a clip whose tracks carry the start-from-current flag (most of the data's crew clips) from the pose the figure is in, running to its key 1 over the first key interval (`Pose::apply_from`; the body from its current shape to the frame of the morph's key 1; `starting_from_pose()`), and cross-fades 0.25 s into any other clip (node transforms by scale/rotation/translation, the body by its positions; `fading()`), turns the figure for the bridge sweep (`StartRotate`, across his sector, about the socket's up axis) and to a contact or to rest (`RotateToTarget`, `RotateToRest`: 50 × the sweep speed) and sets the face. `CrewSet::set_storm` moves the bridge watch between its normal and storm sockets. `part_transforms()`, `body_pose()` / `body_mesh()`, `face_state()`, `facing(socket)` (the way he faces now, turn included). |

State graphs: a station's graph starts in its calm idle state and moves on the cues: the
command room's men turn to the speaker on an order and answer it, switch to their alarmed
idle when the boat is hunted (`Prey`), brace and stumble under depth charges
(`ReadyForShake`, `OnHitGreaterThan`), the planesmen and helmsman turn their wheels with the
rudder order's sign, a man the view looks at turns to it where his graph has `Camera on` ("Viewer attention", below), the planesman cheers when the boat's torpedo hits and sags when it misses
(`Hunter_Success` / `Hunter_Failed`, with the cheer's voice), the chief crouches under fire while surfaced
(`ReadyForShakeSurface`; graphs without those states take it as `Prey`), and the talk states
are left by `TrueDebug` (read as `true`). With crew life tired men play their clips up to 20 %
slower (`TIRED_PACE`, *guess*) and their faces show fatigue and low morale (above); without
it every clip plays at speed 1. Chat (`PlayMsg`, `PlayExtMsg`) is not played; the
game's own speech system says the reports. The bridge watch turns to contacts ("Bridge
watch", below). Faces follow the graph's `FacialChangeSet` /
`LipsChangeSet`; a speaking man's mouth follows the lip-sync keys of the voice line, or its
loudness. Gun crews have no graph: their `ExtAnimCtl` clip on the socket (`POS_88_vert`,
`POS_AA_oriz`, ...) is set by the gun's elevation or bearing; an elevation-driven clip
jolts up by 0.5° times the share of the barrel's recoil still to run after each round
(`world::guns::CREW_KICK_DEGREES`, *reference*; `rendering/moving-parts.md`, "Gun mounts"),
the tower gun crews' clips as well (`animation.md`, "Tower gun crews"). A collision of the
boat or a grounding that did damage gives the bridge and gun crews their collision cue (the
stumble), at most once per 3 s (`room_effects::JOLT_REPEAT_S`, as the rooms' crews:
`interiors.md`, "Damage reactions").

## Crew life

Crew life is the OpenSH+ extra `crew_life` (`simulation/fidelity.md`; off in Faithful, on
in OpenSH+, the Game rules page sets it apart). The game reads it from the running game's
fidelity setting when the game starts (`Crews::set_life`; a loaded save or replay its own)
and puts it into every frame's cues (`CrewCues::life`, outside and in the rooms, recorded
with the other cues). With it:

- men walk to and from their seats (`walk`, above): up from the middle of the bridge and
  down again, between the rooms' seats, from seat to seat when the crew page moves a man;
- a tired man plays his clips up to 20 % slower (`TIRED_PACE`, *guess*);
- the faces show the men's mood: a scared face at low morale, the lids drooping with
  fatigue (`face::mood_expression`, `face::tired_lids`, *guesses*).

Without it a man sent to or from his seat is there, or gone, at once (`walk::settle`, the
man on the bridge shown only while the boat is surfaced), every clip plays at speed 1 (the
graphs' speed action is in no data set) and the faces follow the graphs' `FacialChangeSet`
and the blinks of the head's `FacialExpression` timing alone.

## Viewer attention

The men's eyes and the graphs' `Camera` condition follow the drawn view, a presentation
input that is never one of the crew's recorded cues: the simulation, saves and replays never
depend on it, and two crews recording the same game keep the same timeline whatever the view
did (`crew::tests::attention_leaves_the_recorded_timeline_alone`,
`world::crew::tests::attention_is_not_recorded_and_the_setting_turns_it_off`). The view
setting "crew look at you" (`[Video] CrewLook`, on by default; `game/settings.md`) turns it
off: the eyes look ahead and nobody is looked at.

- **Per drawn frame**, after the crew is posed, the host gives each figure on duty the view's
  eye and direction in his socket space (`CrewSet::attend` with `eyes::Viewer`: outside
  `opensh/src/world/crew.rs`, in the rooms `opensh_render::interior`, `InteriorInput::crew_attention`).
- **Looked at**: the view looks at a man whose head (between his eyes) lies within 15° of
  the view's axis and 5 m of its eye (`eyes::LOOK_AT_DEGREES`, `LOOK_AT_RANGE`, *ours*). At the
  next ticks his graph's `Camera on` holds and `Camera off` does not; once the view looks
  away the reverse. "Looked at" holds for ticks up to 0.5 s after the drawn frame that saw
  it (`eyes::LOOKED_AT_HOLD`, *ours*), so a crew brought up to the game's time after a while
  undrawn (another room, the boat dived) runs that catch-up as not looked at. The chief's
  graph turns him to the view (`CH_s1_d`) and back (`CH_s1_r`) as written; the same holds
  for every graph with `Camera` branches.
- **Eyes**: each eye's target is the view unless the man's graph sent it ahead
  (`EyeballSetTarget` without a target; `EyeballSetTarget CrtCamera` brings it back; every
  head starts on the view). Each eye turns toward the view from its place now (the figure's
  way at rest carried through the eye node's turn from its rest) within the head's limits
  (*data*, `EyeBall`: up and down 7°, sideways 18°), and the eye part turns about its
  centre (`CrewFigure::part_transforms`). When the target changes (the view comes or goes,
  the graph sends the eyes ahead or back) the eyes move from where they are to the new aim
  over the eye's `TargetToTarget` (*data*, 0.4 s; linearly, *ours*); while it stays they
  follow it.

**Reload clip.** The loader's `…_fire` clip plays once from its start, at speed 1, when his
gun's reload ends, and then stays at its end: the gun's `anm_reload` (*data*, `wpn_Cannon`)
names the socket whose clip it is (stock: the 8.8 cm deck gun's loader socket; every
other stock gun names none, so their `…_fire` clips stay at rest). The reload's end is the
tick the simulation's mount finishes the wait a reload starts (`MountMotion::reloaded`,
published per mount in `UnitView::gun_motions`; the gun's reload with the crew's pause, or
a change of round kind's reload cycle, run down at the crew's rate only while the mount is
manned, laid and above the water, so damage and a slow crew delay it). `GunAims::reloads_of`
keeps each rig's clip node and reload end (`ReloadClip`), and the figure's clip time is
the simulation seconds since then (`world::crew::mount_turn`): a function of the game's
time, never of the camera.

## Bridge watch

The lookouts' graph (`POSWatch`) and the watch officer's (`UzoOfficer`) run as the data
has them; *our readings* fix what the data leaves open.

- **Sectors.** Each bridge socket carries a `WatchMan` record (*data*, every conning tower
  of the three sets): the sector the man sweeps (`LeftLimit`..`RightLimit`), the heading
  he starts at (`IniAngle`, clamped into the sector) and his own sweep speed (`RotSpeed`,
  degrees per second), and whether he sweeps from the start (`Active`). Headings are
  bearings from the bow, clockwise, in the tower's frame (the stock lookouts' sectors
  match their posts' names: `POS_NE` 0–90°, `SE` 90–180°, `SW` 180–270°, `NW` 270–360°,
  each socket facing the sector's first limit). Stock type VIIC: start headings 38°,
  145°, 210° and 293°, speeds 6, 7, 5 and 4°/s; the watch officer (`UZO`) 0–360° from 21°
  at 7°/s. A few mod towers give a post another post's record; it is used as given.
- **Scanning.** A man sweeps his sector back and forth, reversing at its limits
  (`GraphRunner::step_watch`); the watch officer's 0–360° sweep goes from 0° round to
  360° and back, across his whole circle. `StartRotate n` sets the speed to n°/s when n
  is above 0 (the graphs' `StartRotate 6,0`: 6°/s) and starts him sweeping; `StopRotate`
  holds his heading. A man outside his sector (after a turn to a contact or to rest)
  comes back into it at the sweep speed, the short way to the nearer limit, and sweeps on
  the way he came. A man placed (or put back after a long time unseen) starts at his
  start heading. With the idle clip
  (`PosW_idle2`) and, at 0.04 per loop each, the random ones (`PosW_ev1..4`, `idle1`,
  `idle3`), the fidgets stopping the sweep while they play (`StopRotate`).
- **Turns.** The turn to a contact (`RotateToTarget`) and back to his rest heading
  (`RotateToRest`) run at 50 × his sweep speed (`WATCH_TURN_FACTOR`, *reference*), 300°/s
  after `StartRotate 6`: a snap. The slower look seen on the bridge may be the
  binocular-raise clip that plays with the turn (`PosW_p2p3`, `UO_ds_bin180`); the rate
  stays open (`open-values/rendering-effects-crew.md`). A turn goes the short way round,
  across north when that is shorter (from 350° to 10° through 0°). A contact dead ahead
  (bearing 0) is a contact like any other: "no contact" is its own state, never a
  bearing.
- **A contact.** The watched contact is the last contact the player's boat gained
  (`ContactGained`; ships, boats and aircraft, not torpedoes) until it is lost
  (`ContactLost`, gone or dead) — `CueTracker::on_contacts` in
  `opensh/src/world/crew/cues.rs`, its bearing taken each frame from the snapshot. While
  there is one, `IsContactTarget` holds: every man stops scanning, turns to face it
  (his sector does not limit the turn) and raises his binoculars (`PosW_p2p3`,
  `PosW_p3p4`, then `PosW_idle4` held). A man in the middle of a fidget turns when it
  ends.
- **On watch.** `IsWatchActive` holds while the man sweeps or is still turning to a
  contact or to rest; held with no turn left (`StopRotate`, or a turn done) it does not,
  and `IsWatchNotActive` does. `IsAtMargin` holds while he faces outside his sector (no
  graph in the three sets uses these two; the name `IsAtMargin` is ours). The watch
  officer's "accomplish rest" states (`…_UO_AcomplishRest`, in the `Stalker`, `Prey` and
  `ReadyForShake` moods: an order to the watch turns him back to rest, `RotateToRest`)
  play `UO_idle1` / `UO_idle2` while that turn is under way and go on to the talk states
  that pass the order once it is done. A man without a sweep speed (none in his record,
  no `StartRotate` yet) turns at once (*ours*), so no graph waits on a turn for good.
- **The watch officer** takes `IsContactTarget 0` for a ship (`UO_ds_bin180` into
  `UO_cs_bin180`, state `…_Target_Sea`) and `IsContactTarget 1` for an aircraft (the
  short-raised `UO_ds_bin30` / `UO_cs_bin30`, `…_Target_Air`): the data's criterion is
  the contact's kind, not its distance (*our reading* of the argument from the state names
  and their `Ship_spotted` / `Aircraft_spotted` messages).
- **Holding and resuming.** After the graph's hold clips the man lowers the binoculars and
  scans again (`…_Resume_Looking`: `PosW_p4p3` / `UO_rs_bin180`, `StartRotate`); while the
  contact is still watched `IsContactTarget` takes him back to it. When the contact is lost
  he leaves the target state at once for the resume state (the clips playing interrupted;
  *ours*) and scans again; a man turned out of his sector comes back into it at the sweep
  speed.
- **Storm watch.** While the player's bridge is in a storm (the snapshot's
  `PlayerView::bridge_storm`: the wind at the boat above its `[Properties]
  StormConditions` wind, or the rain there above its rain value, the test that keeps the
  men off the guns, `simulation/guns.md`; *data*: stock 7 m/s, 0.1 on every boat) the
  watch stands at the conning tower's storm sockets (`POSR_NE`…`POSR_SW`, `UZOR`; in
  the stock towers at the same places and facings) and plays their graphs and clips
  (`POSWatchR`, `UZOR`). Both sets are built, each storm socket with its post's man (where
  both sockets of the post carry a `WatchMan` record; else the storm socket stays empty); one
  set is on duty at a time (`GraphRunner::on_duty`; the other is not drawn, ticked or
  walked, and a post counts once among the men, `CrewSet::manned`). `opensh::world::crew`
  feeds the state each frame (`CrewSet::set_storm`, time-stamped like the cues), and
  each post's man moves at the first tick at or after the change where his clip is at a
  boundary (it has played, or one started within the tick; *ours*) and he is not
  walking: the man on duty goes, the other socket's figure is placed at once in his
  graph's clips at his start heading. A crew brought up to the game's time later
  changes at the same tick.
- **In port** (`CueTracker::set_harbour` / `Crews::set_harbour`, set every frame by the
  window from the career patrol's docked port, `BoardReader::docked` → `Harbour::of_port`:
  `UboatState InHarbor` at a home base, `InHarborNeutral` at a foreign port; at sea, beside
  a tanker or supply ship and outside a career: none): the graphs stop the sweep (`StopRotate`) and loop
  the harbour clips (`POS_out_port_005`, rarely `_007`); no contact is watched there, so
  nobody turns (*our choice*; the watch officer's harbour states do carry
  `IsContactTarget` branches). Alarms still count in port.
- **Direction.** A turn is about the socket's up axis (−Z); the yaw runs counter-clockwise
  seen from above, the headings clockwise, so the yaw is the negative of the heading from
  the rest heading. Checked through
  the whole chain (the conning tower's socket transforms, the boat's rotation as
  `opensh_sim::pose::pose_rotation`, the figure's yaw) by
  `crew::tests::starboard_contact_turns_the_lookouts`: a contact on the starboard beam
  leaves the starboard and the bow lookout facing +90° from the bow in world space.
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
living men there, with crew life walking up from the middle of the bridge and down again; drawn within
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
and one drawn only now run the same ticks and show the same men.

**Above the character-animation compression.** While the time compression is above the
data's `[TIME COMPRESSION] CharacterAnim` (*data*, `Main.cfg`: 4 in all sets;
`CompressionLimits::character_anim`; *our reading*: strictly above, so ×4 still plays) the
crew's cues say so (`CrewCues::quick`, set by the window each frame through `Crews::set_quick`,
outside and in the rooms, recorded with the other cues): each man's clip on show plays on
to its end on the game clock and holds its last pose; what was queued behind it counts as
played; the graph's clip starts, interrupts and voice lines count as done at once
(`GraphRunner::quick_update`), so the graph moves on without playing them. It takes one
step a tick at most (*ours*: a graph whose states wait on their clips' ends would otherwise
run round its loop without end), so under a long stretch of compression a man's state is a
random walk of his graph by his own seed (the runner's), the same however often he was
drawn. Back at or below the threshold each man is in the state his graph reached and its
next clips start from the pose he holds. A man with no clip on show (back from a walk, or
placed) takes his graph's clips as when placed, its voice lines unsaid; a figure without a graph holds the clip of
its idle loop it was in and goes back to the loop by the game clock afterwards, cross-faded;
the walking clip and the gun crews' clips (driven by their gun) run as at any speed (*ours*).
An unseen crew is caught up through the same ticks. The rooms' hanging items swing, and their
props (`PropRunner`) play, on the game clock at any compression (`interiors.md`, "Props").

Differences, documented:
more than `CREW_CATCH_UP` (120 s) unseen, the men are put back into their stations instead
(`CrewFigure::reset`: graph state kept, the clip phased by the game clock as
(game time + phase) mod length, walks at their ends), not replaying the idle branches'
random picks; a clip change during a cross-fade fades from the clip, not from the blend;
the crew runs on the game clock, so up to `CharacterAnim` the men's clips run faster
(above 120 s of game time per frame they are placed anew each frame, in the clips their
graphs reached); voice lines said in a
catch-up more than a second before now are dropped. The camera decides which figures are
drawn and gives the viewer attention (above), never part of the recorded cues; the cues come
from `opensh/src/world/crew/cues.rs`. Memory (measured with `CrewKit::bytes`, `real_crew_bake_follows_the_morphs`): every
room's and playable boat's crew of a set together 21–22 MB, of which the baked bodies of
the 251–252 clips they can reach 18.5 MB (the morphs' own frames are fewer than 12 a
second on average). On the GPU one body and one face mesh per figure.

Viewer: `--interior 7 --crew` (every station of the room), `--unit <boat> --crew` (bridge
and gun crews), `--crew-time <s>` (the crew runs that long), `--crew-cue calm|alarm|shake|
order|speak|fire|surface|hit|tired` (`surface`: shaken surfaced; `hit`: the boat's torpedo hit;
`tired`: every compartment worn out with low morale, with crew life). The rooms' viewer has
the crew look at the view.
