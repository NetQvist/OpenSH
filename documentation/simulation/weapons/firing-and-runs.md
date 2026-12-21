# Weapons: firing, runs, hits and programmes

**Fire.** `Command::Fire` succeeds if the tube is loaded and the boat's keel depth ≤
`TorpLaunchMaxDepth` (VIIC 20 m). The torpedo is spawned (kind `Torpedo`, its class added
to `SimState::classes` at the first shot) in its tube, heading along the boat (stern tubes
reversed). See **Tube doors** below for the starting position and ejection.
The gyro angle (course − launch heading; for a stern tube measured from
the reversed heading, so a stern shot at a target ahead needs nearly 180° and ends on the
reversed heading ± the limit) is wrapped to ±180° and clamped to the dated limit (below;
the data's `max_turn_angle` is read but replaced by it);
the depth setting to 1..25 m (`MIN_RUNNING_DEPTH`, `MAX_RUNNING_DEPTH`:
any setting from 1 m is run, one under 1 m runs at
1 m; the dial 0–25 m, *data* `Menu/cfg/Dials.cfg` `Torp_Depth` in every set). Events:
`TorpedoFired`.

**Run** (`run::advance`). Per tick in 4 fixed
sub-steps. The torpedo keeps its exit speed along the tube. This is its length divided
by the eject time plus the boat's velocity projected onto the launch heading
(`flight::eject_velocity`, *our model*). Ahead motion adds speed to a bow shot and
subtracts it from a stern shot. Speed approaches the setting at 5.15 m/s²
(`run::ACCELERATION`, test
`a_torpedo_gains_5_15_m_s_each_second`). After 10 m of run
(`GYRO_TURN_AFTER`) it turns toward the gyro course at the set speed ÷ 95 m, a rate fixed by the
setting (about 9.3°/s at 30 kt, 13.6°/s at 44 kt), so the path is a little tighter while it still
gathers speed and a 75° turn at 30 kt takes about 8 s *(a fixed 95 m for every
type, no data key)*. Test `gyro_turn_to_course` checks the turn at 30 kt. It
holds depth by pitch: the nose aims at `max_dive_angle` (data; 20° when unset) × the depth
error ÷ 10 m (the full angle from 10 m off, `DEPTH_FULL_ANGLE`), the pitch changing at most
5°/s (`PITCH_RATE`). The requested angle is limited so there is enough depth left for
this step and the return to level at that pitch rate, allowing for acceleration up to
the set speed (*our model*). Different rows of tubes can start at different depths.
Each sound torpedo in a salvo settles at the same ordered depth. OAE can separately
assign a failed shot a running depth of 25 m (see `pistols-and-sightings.md`).
The last step is shortened so the run ends exactly at the
setting's range (`TorpedoRanOut`, `alive = false`; run time about range / speed, e.g.
12 500 m at 30 kn = 810 s). OpenSH removes a spent torpedo at once (the same for any ship it
would meet).
A torpedo that comes down to the sea bed under it (`Outcome::Grounded`: the depth there at or
above its own; a negative depth is the shore) ends its run there. An armed contact pistol
fires on the bottom as on a hull: by the angle it strikes the slope at (`flight::bottom_off_square`:
its heading and pitch against the bottom's slope from the depth a metre either side; a flat
bottom where the depth is not known, so a level run grazes it at 90°), a dud by the type's
dated chance (no date: none) or the flat `dud_chance`; a shot is a `TorpedoPremature` and an
`Explosion` with no target. A dud, or a pistol not yet armed, and the torpedo is lost (`TorpedoRanOut`).
Test `a_torpedo_runs_aground_on_a_bottom_above_its_depth`.

**Hits.** Each sub-step's swept segment is tested against every live ship and submarine's
collision shape: within 100 m of a hull's half
length (`flight::PART_REACH`) a class with `.zon` boxes (`collision::hull`, the same upright
boxes the hull collisions use) is tested box by box, so tapered bows and sterns are struck
where their boxes are; farther off, and for a class without boxes, an oriented box around its
reference point (waterline centre): ±length/2, ±beam/2, from `draught` below to `draught`
above *(guess)*; target pitch and roll are ignored. The angle off square (below) is taken to
the face of the box struck. A torpedo set deeper than the hull passes under the impact
pistol (see "Pistols and failures" for the magnetic pistol).
**The shove on the struck hull** (`physics::impulse`, given where the weapons step resolves a
`TorpedoHit`, contact or under the keel; a dud shoves nothing). The torpedo's impulse (*data*: its
`Detonating.impulse`; read, *ours*, as the speed change it gives a hull of one long ton, as a depth
charge's `explosion_impulse`: 2000 moves a hull of 14 000 long tons 0.14 m/s) pushes the struck
hull at the hit point, horizontally along the torpedo's path; the same push again 1 s
later; and a kick upward at the hit point 0.3 s after the first (*reference*: the three
pushes and their times; the second shove's size, the first's, and the kick's, half the
impulse, are *guesses*, tunables `physics.hit_second_shove` and `physics.hit_kick`). The
first acts at the hit; the later ones wait in the physics table (saved with it) and act at
the start of the physics step of their tick, counted from the step the first one first
moves her, at the hit point in her own frame. A push changes her rates as her mass and
inertia give: her sway and turn rate (her `.sim` mass, yaw inertia `m·(L² + B²)/12`, as
her steering), her heave, pitch and roll rates on her buoyant body (its mass with the water
in her; roll inertia `M·(0.4B)²` about her centre of gravity, pitch inertia as the body's;
`../damage-ships.md`, "Buoyant body"). Her way ahead stays the engines' (*ours*). A push
below her centre of gravity rolls her keel away from the hit (the struck side down), the
kick lifts the struck side; a push off amidships turns her. A small ship moves more than a
large one. A struck boat takes the same pushes (her dived mass as a charge's jolt counts
it): sway, turn, heave and pitch; her cosmetic roll moves by the rate the push gives × the
4 s roll lag, at most 10° (*ours*). A lost ship still on her body is pushed too; a lost
boat or a broken ship is not.
Tests: `physics::impulse` unit tests (sense, times, save, mass);
`a_hit_shoves_the_struck_ship_along_the_path_and_a_dud_does_not`.
The earliest contact counts. Before the dated arming distance ("Pistols and failures": 150–400 m by type and date)
the shooter cannot be hit and any other contact is a `TorpedoDud`, except a soft graze, which
runs on ("Pistols and failures"). An armed
contact is a `TorpedoDud` with the dated chance of "Pistols and failures" below (the data
has the `DudTorpedoes` switch but no rate) or the flat `WeaponsConfig::dud_chance`
(default 0), otherwise `TorpedoHit` plus `Explosion { strength: impulse }` at the contact
point.

**Programmes** (`weapons::pattern`, chosen at launch by `weapons::program` from the class's
guidance and the shooter's TDC pattern dials, `PatternSettings`; also for plain
`Command::Fire` orders). After the gyro turn the torpedo steers by its programme. A
pattern's turns between legs (FaT and LuT) use a circle of 105 m (`run::PATTERN_TURN_RADIUS`),
not the 95 m gyro circle; the first leg after
the straight run is half the set leg, the later ones whole.
- *Straight* (`amun_Torpedo`): hold the gyro course.
- *Ladder* (FaT, `amun_FaTorpedo`): straight run, then legs ahead and astern
  along the **launch axis** (the tube's heading, not the gyro course), each ended by a 180°
  turn, the ladder advancing one turn diameter (210 m) per turn square to the axis on the
  side of the TDC's first-turn dial. It runs as a zig-zag at 90° (`weapons::program` builds
  a `Program::Zigzag` with `base` = launch heading ± 90° for the side dial, `angle` 90°); the
  first leg after the straight run is the one of the two directions nearer the gyro course
  (the shorter turn), so a shot with a gyro angle astern starts with the leg back along the
  axis; the first leg is half the set leg. `Program::Ladder` is no longer built at launch and
  stays only so older saves load. Leg = the data's `Ladder[].leg_length` nearest the
  setting (stock/OAE 800 or 1600 m, GWX 870 or 1570 m; default the first). The data gives
  the FaT II the same ladder.
  Tests: `a_fat_runs_2500_m_unset_and_ladders_along_the_launch_axis`,
  `fat_ladder_lies_along_the_launch_axis_after_a_gyro_turn`; the TDC's attack plot draws the
  same path (`tdc::plot::torpedo_path` passes the launch heading and the gyro course).
- *Zig-zag* (LuT, `amun_LuTorpedo`; our model of the dials Straight Run, Second
  Gyro Angle, Pattern Leg, Pattern Angle): after the
  straight run a turn onto the nearer of `base + angle` and `base − angle` (the one the
  shorter turn from the gyro course reaches; the starboard dial no longer decides it), then
  legs alternate between the two, so the pattern advances along `base` = launch heading +
  second gyro angle;
  turns between legs go through `base`. Angle 90° gives a ladder across `base`. Defaults:
  leg 800 m *(guess: the FaT data's short leg; the LuT data has no leg)*, angle 90° *(guess)*,
  second gyro 0. Test `a_luts_first_leg_is_the_one_nearer_its_gyro_course`.
- *Homing* (`amun_AcousticTorpedo`): homing
  starts after the larger of the class's `straight_run` (data: 300 m in every set) and 400 m
  (`pattern::HOMING_START`); before that it runs straight. Every 2 s (`LISTEN_INTERVAL`) it
  picks the loudest ship (`pattern::listen`): no cone and no fixed range; each ship and boat
  afloat scores her loudness (`pattern::loudness`: her screws' push
  against her main engine's rating ÷ 67.4 (`pattern::LOUDNESS_SCALE`), taken at its steady
  value v²(1 + v) ÷ 67.4, v in m/s, *guess* for that steady figure: 0.1 at 3 kt, 1 a little over
  7 kt, 7.7 at 15 kt; a ship under about 1.61 m/s is under the floor (test
  `loudness_is_the_push_over_67_4`);
  below 0.1 silent, so a stopped or creeping ship is not heard; no noise key; a boat the
  same, dived or surfaced; a ship gathering way is not louder than one holding her speed:
  the screws' present push is not kept) ÷ (1 + (distance ÷ 233 m)²), the distance taken to a point
  a fifth of her length aft of her centre, × a weight from 1 with the torpedo right
  astern of her to 0.2 right ahead of her, × a weight from 1 for a ship dead ahead of the
  torpedo to 0.1 right astern of it (smooth half-cosines); the best above 0.1 is chosen. It
  does not steer at her: until the next listen it turns at its full rate (the 95 m circle)
  towards the side she lies on; dead ahead (within 0.1°, *ours*) or none chosen leaves its
  heading. So it weaves onto the loudest ship's stern quarter. The firing boat counts once the
  torpedo is armed (she is heard as soon as it homes). No decoys yet. The acoustic classes are 1943+ in `Basic.cfg`,
  outside the 1940 slice; implemented behind the class
  type.
- Straight run (FaT, LuT): the TDC dial; automatic (dial unset) = the TDC solution's run
  distance, so the pattern starts where the torpedo would have met the target; without a solution or for plain fire
  orders the class's `straight_run` (LuT data: 2500 m; a LuT whose data leave it unset 2500 m,
  `LUT_STRAIGHT_RUN`) or, for a FaT, whose data have none, 2500 m as well
  (`DEFAULT_STRAIGHT_RUN`; it was 1000 m *(guess)*). Clamped to the speed setting's range.

**Tube doors.** Each tube has an outer door (`weapons::Door { open, travel, hold, shot }`,
saved with the tube): `travel` 0 shut .. 1 open moves at 1 / `DOOR_SECONDS` (5 s, *data*:
the model's door clip) towards open while the door is ordered open
or held. The rules:
- **Opening.** `WeaponsCommand::TubeDoor { tube, open }` (the attack panel's `Q` / `W`, every
  tube of the salvo selection at once) orders it. Only a loaded tube opens: an open order for
  an empty tube or one being reloaded or unloaded is ignored (the panel says "Tube N empty,
  sir!" or "Tube N loading, sir!", `en_menu.txt` 648 and 649).
- **Firing.** A tube opened in advance fires at once. A shot from a tube whose door is not
  fully open (`auto_open` is true in every set's data) orders it open and waits on the tube
  (`Door::shot`, `TubeView::shot_waiting`); the torpedo leaves in the tick the door is fully
  open (5 s from shut). The TDC's fire order (`tdc::fire`) opens every firing tube's door
  together (`weapons::open_for_shot`) and schedules its shots from the moment the last is
  open, a salvo's then `SALVO_INTERVAL` apart, each aimed when it leaves; a second fire order
  while they wait is refused like one during a salvo. `W` while a shot waits drops it.
- **After the shot.** The torpedo slides out of the tube over the boat's eject time
  (`eject_time`, *data*, `wpn_SubTorpedoSys`, read into `SubmarineFit::eject_seconds`: 1.2 s
  in stock, 1.2 or 1.271 in the packs; `EJECT_SECONDS` = 1.2 s when not set, never under
  `EJECT_MIN_SECONDS` = 0.5 s:): meanwhile it moves
  with the boat (`TorpedoRun::ejecting`) and starts its own run at the end of it. It starts
  inside its tube with its nose at the tube's mouth (`launch::tube_start`): the middle of the
  tube's door in the boat's model (`SubmarineParams::tube_mouths`, from
  `opensh_assets::tube_doors`: bow tubes side by side at their own places, the stern tube
  aft, the height from the model, at least 0.5 m down); a tube the model has no door for
  starts at the hull's tip (`hulls` length, `TUBE_DEPTH` below the boat); the TDC's launch point (`LoadedTube::offset`) is the mouth's distance along the launch heading, else half the hull length. During the eject it
  slides along the tube, its own length (`TorpedoParams::length`: the class's model's bounding
  box along its axis, *data*, 7.1-7.5 m; `TORPEDO_LENGTH` 7.2 m where no model is found)
  over the eject time. If its tail clears mid-tick, the remaining time advances the run.
  Test `four_tubes_keep_moving_and_level_at_the_ordered_depth` checks both eject times
  and both directions of depth change. The door is
  held open for that time and then shuts by itself over the same 5 s *(guess: the clip
  played back)*; the empty tube cannot be opened again until it is reloaded.
- **Reloads.** The room works on a tube (reload or unload) only with its door shut: the work
  waits while the door is held open and shuts (6.2 s after a shot); a reload or unload also
  orders the door shut. Real U-boats likewise shut the outer door and drained the tube into
  the bilge before the next torpedo went in through the inner door (background: the
  armament notes at <https://uboatarchive.net/KTB/KTBNotesArmament.htm>).

`UnitView::tube_doors` carries the shares (`Launcher::doors`) for the model's doors;
`WeaponsState::open_doors_at_once` opens every loaded tube without the door time (scenarios
and tests).

**Launch depth.** With the keel below the class's `TorpLaunchMaxDepth`
(`depths.torpedo_launch`, *data*: II 16 m, VII and IX 20 m, XXI 50 m) a shot and an order to
open a door are refused: `SimEventKind::OrderRefused { reason: CrewRefusal::TooDeepToLaunch }`,
the weapons officer's "Too deep to launch torpedoes, sir!" (`en_menu.txt` 4527) with his
voiced clip. Shutting is always allowed; a torpedo's
running depth is its own setting.

**To check:** dud and premature rates with `DudTorpedoes`
per year and pistol, the under-keel damage, how far away AI ships see a wake and how
they evade; torpedo speed and run time per setting (check
that range/speed holds), gyro turn radius, arming distance (shortest range that still
detonates), tube reload time per boat (and with `RealisticReload` off), transfer time from
external containers, dud rate with `DudTorpedoes` on, the minimum running depth, the depth
a torpedo leaves the tube at, the launch-depth limit, and whether a torpedo set just below
the keel hits with the impact pistol; pattern geometry (FaT turn size and leg lengths on the
attack map, FaT II circle or ladder, what the LuT dials do); seeker range, cone, the speed
a target must make to be heard, and whether the seeker can acquire the firing boat.
