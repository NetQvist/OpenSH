# Weapons

## Weapons

Module `weapons` (`src/crates/opensh-sim/src/weapons/`: `mod.rs` table and queries;
`launcher.rs` tubes and reloads; `transfer.rs` deck transfers and reload rates; `launch.rs`
orders, doors and the shot; `flight.rs` the tick (launchers, each torpedo's run and outcome);
`run.rs` torpedo motion and hull test; `pattern.rs` run programmes; `load.rs` data).
Straight runners, FaT ladder and LuT zig-zag patterns, and acoustic homing (see
"Programmes" below). Values marked *(guess)* are not in the data, the manual or history;
history for this section: `notes/history/torpedoes.md` (data vs history differences there:
G7a ranges, gyro limit 135° vs 90°, depth dial 25 m vs 12–15 m; the data wins).

**Data.** Torpedo classes are the `amun_Torpedo` controllers (and the wrappers
`amun_FaTorpedo`, `amun_LuTorpedo`, `amun_AcousticTorpedo`) of `data/Library/Torpedo.sim`,
named after their target node in `Torpedo.dat` minus the library prefix (`G7a_TI`,
`G7e_TII`, ...); `type` is the `[TORPEDO_TYPEn]` / loadout index. `Speeds[]` = (knots,
metres) per speed setting, `max_turn_angle` = largest gyro angle, `max_dive_angle` = depth
change slope, `depth` = default depth, `Detonating.impulse` = warhead strength. Every set
has 11 classes, types 0..10 (stock: impulse 2000, gyro 135°; OAE: 3000, 135°; GWX: 2000,
90°, single speed for the FaT I and LuT I). Submarine fits (`load_submarine_fit(vfs, unit
or ClassName, year)`): tube count, `Rooms.*.load_time` and `External.*.xfer_time` from
`wpn_SubTorpedoSys` in the unit `.sim`; bow/stern tubes and the default load of the year
from `Basic.cfg` `[SUBMARINE_AMMOn]` (version found as the `[SUBMARINEt]` `Name<k>` the
`ClassName` ends with); `ForeResExtra` counts as bow-room reserve; the salvo presets
(`SubmarineFit::salvos`, `SalvoPreset`: the tubes in the data's order and `mask()`) are
the unit `.cfg` `[Salvo]` rows (`1=1,3,2,4`: 1-based tube numbers) in key order
(`WeaponsState::salvos`; position n of the TDC's salvo knob). A salvo fires in tube order. Launch depth
(`TorpLaunchMaxDepth`) and hull dimensions come from `physics` params. Stock VIIC 1940:
4 bow + 1 stern tube loaded (G7a/G7e), reserve 6 + 1, external 1 + 1. Mod-only AI boats
without `wpn_SubTorpedoSys` get no fit. A boat no `[SUBMARINE_AMMOn]` lists (the OAE and GWX
VIIF) has the `.sim`'s tubes and no load; when the class is added its stern tubes are those
whose door lies aft of midships in the model (`SubmarineFit::split_by_model`: the VIIF 4 + 1,
*data*; the VIIF is not playable, `HumanPlayable=NO`, so the split is *ours*, kept,
twoteam/behaviour_spec_two_team.md 2.16 (A)). The model's doors are numbered by side to match: the bow doors
first, then the stern doors, each in the `.sim` order (`opensh_assets::tube_doors`).

**Tubes.** A fit is registered per submarine class name (`WeaponsState::register_fit`)
before spawning; `on_spawn` copies it. Tube indices: bow tubes first, then stern tubes.
With the weapons page's "Auto Loading" switch on (the start: the original reloads by
itself at the default settings, observed) a fired tube reloads from its own room's store,
taking the torpedo in the **last filled place** whatever its type (so the bow room's extra
places empty first; observed in the original stock game; see
"Stores and moves"); with it off the tube stays empty until the player drags a torpedo in. With
`WeaponsState::unlimited_torpedoes` set (multiplayer's "unlimited torpedoes"; saved as
`unlimited_torpedoes` in the weapons section only when set) a player boat's fired
torpedo is put back into its room's store, so reloads never run out and keep their times
(tests: `tests/it/weapons.rs` `unlimited_torpedoes_*`, `weapons/save.rs`). A
reload takes
`load_time` *(data)* × 60 s *(fitted: stock 1.32 → 79 s with a fresh crew, the large late boat's 0.35
→ 21 s)* at the torpedo room's crew level, and 6 times as long with `RealisticReload` on
(`weapons::REALISTIC_RELOAD_FACTOR`). The room's speed by efficiency level is
`EfficiencyLevel::reload_speed`: High 1, Normal 2/3, Minimal 1/3; a room below its row's
`Interval1` (None) reloads nothing, whatever men are in it, until men are added or a
qualified officer takes the seat (twoteam/crew_spec_two_team.md 7.1 (A); no reduced pace; the
earlier Minimal-pace fallback is gone). The stock Type IIA starts its careers with 5 men in
its bow room, which the specification puts at about 4.7 against `Interval1` 5.1, so its first
reload waits for a man more (the start crew's level is printed by the ignored real-data
test `real_crew_under_manned_iia_bow_room_reloads_nothing`); an
empty room does not reload, nor does any room while rigged for silent running (stock manual; `weapons::reload_rates`). So the stock medium boat reloads a tube in 120 s at a Normal crew with the
switch off (*observation*, `notes/observed/combat/sinking.md`: two tubes fired together reported
ready after about 2 and 4 min; the anchor) and in about 8 min fresh, 12 min Normal, 24 min
Minimal with it on (observed in play: fresh about 8 min, a tired room about
12, a badly undermanned one about 24; the large late boat about 3.5 min). Fatigue and a
short crew lower the level (the men's effect, `1 − CoefFatigue·fatigue` each, against the
`[COMPARTMENT]` thresholds, see "Crew"), so they lengthen the reload. Each room reloads one
tube at a time, oldest first, and the bow and stern rooms work at the same time (observed
with the switch off; confirmed for the switch on by observed in play);
`TubeView::reload_seconds` includes the wait.

**Stores and moves** (`weapons::stores`; `Command::Weapons(WeaponsCommand)`). Each store is
a row of places from the `Basic.cfg` counts (`StoreSlots`: `ForeResIntern`, `ForeResExtra`,
`AftResIntern`, `ForeResExtern`, `AftResExtern`, *data*); the bow room's extra places
(`ForeResExtra`, the page's red "Extra Reserves": torpedoes under the forward room's floor
plates) are the **last places of the bow room's store**, loaded like the others (same reload
time and crew); the yearly entries fill them too (stock: 2 on the VII and IX types, 0 on
the II and XXI). Observed in the original stock game: a tube
reloaded by itself takes the last filled place; a torpedo pulled out of a tube goes to the
**first free place** (normal racks before the red ones); red places get no special
treatment on the page. `WeaponsCommand::AutoLoading(bool)` sets the switch (on: empty tubes
start reloading at once). `WeaponsCommand::Move { from, to }` (`StorePlace`: tube, bow/stern
store, bow/stern deck group, and the index) is a drag (`move_torpedo`); a refusal emits
`TorpedoMoveRefused { unit, reason }` (`TransferRefusal`; the game says "Transfer not
possible!", string 721, except for a drop on a loaded tube, which just springs back).
Rules (observed in play, and the observation above):
- **In port** (`stores::set_in_port`): anything, at once (not set by the game yet: the sim
  has no port state).
- **Same room, at sea**, also submerged: store → empty tube and tube → tube take one reload
  time in the room's queue (one tube at a time per room); tube → store (unloading, to swap a
  type) takes one reload time and is refused while the tube is at work (`Busy`) or the store
  has no place left (`NoRoom`; places promised to torpedoes on their way count as taken);
  store ↔ store places swap **at once**, red and normal alike, even during an attack; a drop
  on a loaded or working tube is refused (`Occupied`).
- **Bow ↔ stern**: never at sea (`OtherRoom`), the deck groups included (each group serves
  its own room).
- **Deck containers** ↔ their room's store (a container torpedo comes below whenever the
  room has a free place, a red one included; a store torpedo goes up to a free container):
  only surfaced (`NotSurfaced`), with no hostile ship, aircraft or surfaced boat held within
  `DECK_WORK_ENEMY_RANGE` *(guess 10 km)* (`EnemyNear`) and in a reasonable sea (`RoughSea`:
  the wind above the boat's `StormConditions` wind, see "Guns"; without that data a
  significant wave height above `TRANSFER_MAX_WAVE_HEIGHT`, *guess 1 m*). Whether weather
  blocks the move or only the crew's will is not known; OpenSH refuses and pauses. One torpedo
  at a time per boat (`Busy`), taking the transfer time of `weapons::load`
  (`xfer_time` *(data: 6.6 on every boat)* × 60 s = 6.6 min, 40 min with `RealisticReload`:
  observed: about 6½ and 40 min; at the normal rate whatever the crew,
  *guess*); the work pauses while deck work is not
  allowed. Containers never go straight into a tube or among
  themselves (`NotAllowed`). `weapons::start_transfer(state, unit, stern)` moves the first
  container torpedo of a group (API kept for tests).
- **Deck containers under the packs' rules** (`Tuning::external_reload`; OAE and GWX, stock
  none): deck work runs only at Ahead Slow or slower (`TooFast`: the telegraph, or the step
  nearest an ordered speed, above Ahead Slow, ahead or astern). With
  `Tuning::dive_waits_for_transfer` a dive order while a transfer runs is refused with the
  time left ("We must wait N minutes to dive", `DiveRefused`). An alarm breaks the transfer
  off (`weapons::interrupt_transfer`): an enemy coming within `DECK_WORK_ENEMY_RANGE`, or a
  crash dive ordered during the transfer. The torpedo goes back where it came from and the
  crew secures the deck for a time drawn uniformly between the two values of
  `ExternalReloadSecure` (packs 4–13 min, mod-pack documentation; our reading of their
  "4–13 minute interruption" as the securing time); every dive order meanwhile is refused
  with the time left (the crash dive's with the alarm line, "Alaaaarm! We must wait …"), and
  no new transfer starts (`Busy`). The bad-weather limit is the boat's own deck-work limit
  above. The packs' lines "Reloading external torpedoes." / "External torpedoes
  reloaded." / "Bad weather. Cannot reload external torpedoes." / "We can dive now" (menu
  strings 4819–4821, 4824) are the interface's: `EventLog::observe_status` says them when
  `StoresView.transfer` starts or ends and `securing` runs out (not when an alarm broke the
  transfer off), and the refused start in a rough sea says 4821 (`Report::DeckWork`); only
  where the data has the string (stock does not).
Snapshot: `StoresView` (places as `Option<type index>`, `fore_extra`, `auto_loading`,
`transfer`, `securing`: seconds left to secure the deck). Tests: `tests/it/weapons.rs` `deck_transfer_*`, `auto_loading_*`, `moves_*`,
`a_refused_move_is_reported`, `deck_containers_*`; real data `tests/it/real_weapons_page.rs`.

**Fire.** `Command::Fire` succeeds if the tube is loaded and the boat's keel depth ≤
`TorpLaunchMaxDepth` (VIIC 20 m). The torpedo is spawned (kind `Torpedo`, its class added
to `SimState::classes` at the first shot) at the bow (stern) end of the hull, 3 m below the
boat's reference point *(guess)*, heading along the boat (stern tubes: reversed), and runs
at the set speed. The gyro angle (course − launch heading; for a stern tube measured from
the reversed heading, so a stern shot at a target ahead needs nearly 180° and ends on the
reversed heading ± the limit) is wrapped to ±180° and clamped to the dated limit (below;
the data's `max_turn_angle` is read but replaced by it);
the depth setting to 1..25 m (`MIN_RUNNING_DEPTH`, `MAX_RUNNING_DEPTH`;
twoteam/behaviour_spec_two_team.md 2.20 (A): any setting from 1 m is run, one under 1 m runs at
1 m; the dial 0–25 m, *data* `Menu/cfg/Dials.cfg` `Torp_Depth` in every set; the manual's 3 m
minimum is not the run's; A? whether the fire control refuses shallow settings). Events:
`TorpedoFired`.

**Run** (`run::advance`; twoteam/behaviour_spec_two_team.md 2.20 (A)). Per tick in 4 fixed
sub-steps. The torpedo leaves the tube with the boat's speed and gains 5 m/s every second
(`run::ACCELERATION`) up to its setting (about 3 s to 30 kt). After 10 m of run
(`GYRO_TURN_AFTER`) it turns toward the gyro course at the set speed ÷ 95 m, a rate fixed by the
setting (about 9.3°/s at 30 kt, 13.6°/s at 44 kt), so the path is a little tighter while it still
gathers speed and a 75° turn at 30 kt takes about 8 s *(2.8 (A), round 7: a fixed 95 m for every
type, no data key; the observed turn, a 75° gyro angle within about 3 s at 30 kn, at most about
35 m, `notes/observed/combat/torpedo-camera.md`, disagrees; the analysis team keeps the rule,
A? how the observation was judged)*. Test `gyro_turn_to_course`: at 30 kt a 90° turn ends about
3 m inside the plain 10 m + 95 m arc. It
holds depth by pitch: the nose aims at `max_dive_angle` (data; 20° when unset) × the depth
error ÷ 10 m (the full angle from 10 m off, `DEPTH_FULL_ANGLE`), the pitch changing at most
5°/s (`PITCH_RATE`), and it moves along its pitched heading, so it eases onto its depth and
can overshoot by a metre or two. The last step is shortened so the run ends exactly at the
setting's range (`TorpedoRanOut`, `alive = false`; run time about range / speed, e.g.
12 500 m at 30 kn = 810 s). In the original a spent torpedo stops, loses its pistol and sinks
harmlessly; OpenSH removes it at once (the same for any ship it would meet).

**Hits.** Each sub-step's swept segment is tested against every live ship and submarine's
collision shape (twoteam/behaviour_spec_two_team.md 2.20 (A)): within 100 m of a hull's half
length (`flight::PART_REACH`) a class with `.zon` boxes (`collision::hull`, the same upright
boxes the hull collisions use) is tested box by box, so tapered bows and sterns are struck
where their boxes are; farther off, and for a class without boxes, an oriented box around its
reference point (waterline centre): ±length/2, ±beam/2, from `draught` below to `draught`
above *(guess)*; target pitch and roll are ignored. The angle off square (below) is taken to
the face of the box struck. A torpedo set deeper than the hull passes under the impact
pistol (see "Pistols and failures" for the magnetic pistol). Not built: the hit's shove on
the struck hull (2.20 (A): the torpedo's `impulse` at the point, again about 1 s later, and a
vertical kick at 0.3 s; the ship's body has no sway state, and the later pushes' sizes are
A?).
The earliest contact counts. Before the dated arming distance ("Pistols and failures": 150–400 m by type and date,
twoteam/behaviour_spec_two_team.md 2.5 (A)) the shooter cannot be hit and any other contact is a `TorpedoDud`. An armed
contact is a `TorpedoDud` with the dated chance of "Pistols and failures" below (the data
has the `DudTorpedoes` switch but no rate) or the flat `WeaponsConfig::dud_chance`
(default 0), otherwise `TorpedoHit` plus `Explosion { strength: impulse }` at the contact
point.

**Programmes** (`weapons::pattern`, chosen at launch by `weapons::program` from the class's
guidance and the shooter's TDC pattern dials, `PatternSettings`; also for plain
`Command::Fire` orders). After the gyro turn the torpedo steers by its programme. A
pattern's turns between legs (FaT and LuT) use a circle of 105 m (`run::PATTERN_TURN_RADIUS`;
twoteam/behaviour_spec_two_team.md 2.20 (A)), not the 95 m gyro circle; the first leg after
the straight run is half the set leg, the later ones whole (2.20 (A)).
- *Straight* (`amun_Torpedo`): hold the gyro course.
- *Ladder* (FaT, `amun_FaTorpedo`; manual p. 52): straight run, then a 180° turn to the
  chosen side, a leg, a 180° turn to the other side, and so on until the range is spent. The
  rungs lie along the gyro course and the ladder advances one turn diameter (210 m) per turn
  to the side of the first turn; with the half first leg the rungs lie about the point half a
  leg short of the straight run's end. Leg = the data's `Ladder[].leg_length` nearest the
  setting (stock/OAE 800 or 1600 m, GWX 870 or 1570 m; default the first). The data gives
  the FaT II the same ladder; the manual describes a circle for it *(data wins; to observe)*.
- *Zig-zag* (LuT, `amun_LuTorpedo`; our model of the manual's dials Straight Run, Second
  Gyro Angle, Pattern Leg, Pattern Angle, p. 20, which it does not define): after the
  straight run, legs alternate between `base + angle` and `base − angle` (first to the
  chosen side), so the pattern advances along `base` = launch heading + second gyro angle;
  turns between legs go through `base`. Angle 90° gives a ladder across `base`. Defaults:
  leg 800 m *(guess: the FaT data's short leg; the LuT data has no leg)*, angle 90° *(guess)*,
  second gyro 0.
- *Homing* (`amun_AcousticTorpedo`; twoteam/behaviour_spec_two_team.md 2.19 (A)): homing
  starts after the larger of the class's `straight_run` (data: 300 m in every set) and 400 m
  (`pattern::HOMING_START`); before that it runs straight. Every 2 s (`LISTEN_INTERVAL`) it
  picks the loudest ship (`pattern::listen`): no cone and no fixed range; each ship and boat
  afloat scores her loudness (`pattern::loudness`, 2.19 (A), round 9: her screws' push
  against her main engine's rating ÷ about 67, taken at its steady value v²(1 + v) ÷ 67,
  v in m/s, A? for that steady figure: 0.1 at 3 kt, 1 a little over 7 kt, 7.7 at 15 kt;
  below 0.1 silent, so a stopped or creeping ship is not heard; no noise key; a boat the
  same, dived or surfaced; a ship gathering way is not louder than one holding her speed,
  as the item has it: not built, the screws' present push is not kept) ÷ (1 + (distance ÷ 233 m)²), the distance taken to a point
  a fifth of her length aft of her centre (A?), × a weight from 1 with the torpedo right
  astern of her to 0.2 right ahead of her, × a weight from 1 for a ship dead ahead of the
  torpedo to 0.1 right astern of it (smooth half-cosines); the best above 0.1 is chosen. It
  does not steer at her: until the next listen it turns at its full rate (the 95 m circle)
  towards the side she lies on; dead ahead (within 0.1°, *ours*) or none chosen leaves its
  heading. So it weaves onto the loudest ship's stern quarter. The firing boat counts once the
  torpedo is armed (2.19 (A), round 9: she is heard as soon as it homes). No decoys yet. The acoustic classes are 1943+ in `Basic.cfg`
  (`notes/content/rules/boats.md`), outside the 1940 slice; implemented behind the class
  type.
- Straight run (FaT, LuT): the TDC dial; automatic (dial unset) = the TDC solution's run
  distance, so the pattern starts where the torpedo would have met the target (manual: the
  run is set to carry the torpedo into the convoy); without a solution or for plain fire
  orders the class's `straight_run` (LuT data: 2500 m; a LuT whose data leave it unset 2500 m,
  `LUT_STRAIGHT_RUN`, 2.20 (A?)) or, for a FaT, 1000 m *(guess)*. Clamped to the speed
  setting's range.

**Tube doors.** Each tube has an outer door (`weapons::Door { open, travel, hold, shot }`,
saved with the tube): `travel` 0 shut .. 1 open moves at 1 / `DOOR_SECONDS` (5 s, *data*:
the model's door clip, `notes/formats/dat/README.md`) towards open while the door is ordered open
or held. The rules (`notes/observed/combat/torpedo-camera.md`, "The doors"):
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
  `EJECT_MIN_SECONDS` = 0.5 s: twoteam/behaviour_spec_two_team.md 3.4 (A)): meanwhile it moves
  with the boat (`TorpedoRun::ejecting`) and starts its own run at the end of it. It starts
  inside its tube with its nose at the tube's mouth (`launch::tube_start`): the middle of the
  tube's door in the boat's model (`SubmarineParams::tube_mouths`, from
  `opensh_assets::tube_doors`: bow tubes side by side at their own places, the stern tube
  aft, the height from the model, at least 0.5 m down); a tube the model has no door for
  starts at the hull's tip (`hulls` length, `TUBE_DEPTH` below the boat); the TDC's launch point (`LoadedTube::offset`) is the mouth's distance along the launch heading, else half the hull length. During the eject it
  slides along the tube, its own length (`TorpedoParams::length`: the class's model's bounding
  box along its axis, *data*, 7.1-7.5 m; `TORPEDO_LENGTH` 7.2 m where no model is found)
  over the eject time, so its tail clears the mouth as the run starts. The door is
  held open for that time and then shuts by itself over the same 5 s *(guess: the clip
  played back)*; the empty tube cannot be opened again until it is reloaded. Not modelled:
  the boat's motion added to the torpedo's at the start of its run.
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

**To measure black-box in the original:** dud and premature rates with `DudTorpedoes`
per year and pistol, the under-keel damage, how far away AI ships see a wake and how
they evade; torpedo speed and run time per setting (check
that range/speed holds), gyro turn radius, arming distance (shortest range that still
detonates), tube reload time per boat (and with `RealisticReload` off), transfer time from
external containers, dud rate with `DudTorpedoes` on, the minimum running depth, the depth
a torpedo leaves the tube at, the launch-depth limit, and whether a torpedo set just below
the keel hits with the impact pistol; pattern geometry (FaT turn size and leg lengths on the
attack map, FaT II circle or ladder, what the LuT dials do); seeker range, cone, the speed
a target must make to be heard, and whether the seeker can acquire the firing boat.

**Pistols and failures** (`weapons::reliability`; manual pp. 20, 41, 51; history
`notes/history/torpedoes.md`). The TDC's pistol setting (`Pistol::Impact` / `Magnetic`,
now `weapons::Pistol`, re-exported as `tdc::Pistol`) goes with every shot
(`Shot::pistol`, `TorpedoRun::pistol`; plain `Command::Fire` takes the TDC's).
- *Magnetic + impact* (twoteam/behaviour_spec_two_team.md 2.18 (A)): from its arming
  distance the pistol feels the nearest surface within 2 m of the torpedo's centre, all round
  (`MAGNETIC_REACH`, the same for every type, set and date): the boxes the torpedo is tested
  against and, 2.18 (A?), the sea bed. Its reading is how steep that surface's direction is
  (1 straight overhead) when it lies within 45° of straight above or below
  (`MAGNETIC_CONE`), else 0 (`run::magnetic_reading`). It fires as soon as the reading falls
  a twentieth below the highest it has had on the run (`MAGNETIC_FALL`,
  `TorpedoRun::magnetic_peak`): passing within 2 m under a flat bottom it fires near the
  bottom's far side, under a narrow one soon after the keel; one more than 2 m under a hull,
  or passing alongside, never fires. Under a hull: `TorpedoHit` +
  `TorpedoUnderKeel` + `Explosion { impulse × UNDER_KEEL_FACTOR }` (3 *(guess; manual: an
  under-keel hit vents the whole blast and can sink a battleship)*; the damage model takes
  the explosion's charge, so it breaks ships up to about 32 000 t, and a ship with keel data
  by her keel: 450 effect units at the keel box, `damage::keel`); at the sea bed a
  `TorpedoPremature` and `Explosion` with no target. A contact still fires the impact part.
  There is no chance of failing to sense (2.18 (A)); the only random failures are the
  premature of 2.6 and, in OAE, the packs' failure at firing below.
- *Failures* with a mission date (`WeaponsConfig::date`, `YYYYMMDD`; `None` = no dated
  failures). The stock data has the `DudTorpedoes` switch but no rates. The torpedo types
  fall into three groups by the data's `type` (`TorpedoFamily::of_type`: the index of
  `Basic.cfg` `[TORPEDO_TYPEn]`, whose comments name the types, *data*; `TypeGroup`,
  twoteam/behaviour_spec_two_team.md 2.6 (A)): early (the `T_I` family before 1943-07-01,
  `T_II`), middle (the `T_III` family; the `T_I` family from 1943-07-01) and late (`T_IV`,
  `T_V`, `T_XI`, `T_VII`); that date is the only one. The date is the running date of the
  mission clock when the torpedo enters its tube (B 2.5, 2.6 (A), round 4; only the year and
  month count), not the moment of firing: its pistol, dud chances, magnetic rating,
  arming distance, gyro limit and the packs' failure rate are those of that day,
  including tubes loaded at the start and on a save load. Each loaded tube is stamped at the
  next tick after the torpedo enters it (the start, a finished reload, a move from a store; the
  stamp is saved with the tube, a save without one stamps anew; `flight::stamp_tubes`, `Tube::loaded_on`) with
  `flight::running_date`: the sky clock's UTC date at the present second, or without a sky
  the start date (`WeaponsConfig::date`) plus the whole days run; the fired torpedo carries
  it (`TorpedoRun::dated`). **Dated arming distance** (`TorpedoParams::arming_on`; B 2.5 (A)):
  the `T_I` family (types 0, 1, 7) 250 m before 1943-07-01 and 150 m from then; `T_II` 250 m;
  the `T_III` family, `T_XI` and `T_VII` (3, 4, 8, 9, 10) 150 m; `T_IV` 400 m; `T_V` 300 m;
  without a date the class's data. **Dated gyro limit** (`TorpedoParams::gyro_limit_on`,
  `LoadedTube::max_gyro`; B 2.8 (A), round 5): 95° before 1941-05-01, 135° from then (without
  a date 135°, *ours*), for every type in every set; it replaces the class's own
  `max_turn_angle` (GWX's 90° has no effect on the run; A? whether any dial reads the key);
  the launch and the TDC's plot clamp the gyro angle to it. With the switch **off** every chance
  is a quarter (`OPTION_OFF_SCALE`, `Reliability::scaled`), except a graze past 90 degrees,
  which always fails. Rolled at launch from
  the seed, the tick and the torpedo (`launch_faults`, `Faults`;
  `reliability::reliability(date, family, propulsion)`):

  | Rate | Early | Middle | Late | Source |
  |---|---|---|---|---|
  | Impact, under 40 degrees off square | 1 % | 1 % | 1 % | 2.7 (A) |
  | Impact, 40 to 69 degrees | 33 % | 5 % | 1 % | 2.7 (A) |
  | Impact, 69 to 85 degrees | always | always | 1 % | 2.7 (A) |
  | Impact, 85 to 90 degrees | always | always | 50 % | 2.7 (A) |
  | Impact, past 90 degrees (running along or away from the face) | always | always | always | 2.7 (A) |
  | Magnetic premature: rating | 0.5 | 0.15 | 0.05 | 2.6 (A) |
  | Magnetic fails to sense | none | none | none | 2.18 (A) |
  | Depth error, circular runs | none | none | none | 2.20 (A?) |

  The angle off square is taken to the face of the box the torpedo strikes
  (`run::off_square`: the side or the end nearest the contact point; 0 square on, past 90
  degrees when a faster ship's bow overtakes the torpedo); `Reliability::impact_dud`,
  `IMPACT_BANDS`. A magnetic premature is a hazard per second of sea state × rating ×
  speed (kn) ÷ the speed setting's range (m), so a constant hazard per metre past the
  arming distance, the same at every speed (`Reliability::premature_hazard`, drawn once at
  launch into `Faults::premature_at`): a full run carries about 1.9 × sea state × rating;
  none in a calm. The sea state is the modelled sea's WMO figure (the enemy's wave figure,
  `launch::sea_state`). It detonates as `TorpedoPremature` + `Explosion` at the torpedo,
  which still damages a ship close by. No torpedo runs deeper than set or in circles
  (2.20 (A?): nothing was found that makes it, apart from the packs' failure at firing, 25 m);
  the historical G7e depth fault and circular runners (`notes/history/torpedoes.md`) are not
  modelled, and `TorpedoCircling` is never sent.
  `WeaponsConfig::dud_chance` adds a flat dud chance on top (tests, mods). A dud on an
  armed pistol that is only a soft graze runs on (B 2.7 (A); A? for the exact speed): the
  torpedo's speed into the struck face, relative to the target, is below 0.4 m/s
  (`run::SOFT_GRAZE_SPEED`, `run::closing_speed`: at 15-22 m/s within about 1-1.5 degrees of
  parallel). It is put back exactly on the face (no clearance) and
  bounces relative to the struck ship (`run::graze`, B 2.7 (A), round 4): its velocity into
  the face, relative to her, comes back out at 0.3× (`GRAZE_BOUNCE`), the motion along the
  face is kept, and its heading follows the new velocity over the ground (the stand-in for
  "along the face"), the pistol stays armed, and it can strike again and fire (the same
  impact roll against the new angle). A harder dud ends the run (`TorpedoDud`: it stops and
  is gone), so nearly every dud does.
- *The packs' failure at firing* (`Tuning::torpedo`, profile `[TORPEDOES]
  WaveDepthFailure`: on in OAE, off in GWX and stock; twoteam/behaviour_spec_two_team.md 2.6
  (D values, A rule)). Added to the failures above, it replaces nothing and does not depend
  on `DudTorpedoes`: a torpedo fails at firing with its period's rate for the pistol set
  (`FailurePeriods`, read from the packs' patch settings file `Val3`..`Val8`: OAE impact
  20 %, from July 1940 10 %, from July 1942 5 %; magnetic 35 %, 20 %, 10 %) when set at
  least 0.4 × wind deep (m, wind in m/s), 98 % when shallower than wind / 4, linear between
  (`TorpedoTuning::launch_failure_chance`), and then runs at 25 m (`wave_depth_fault`).
- *Torpedoes seen by lookouts* (`weapons::wake`): a ship turns away from a torpedo only
  when a lookout sees it (twoteam/ai_escorts_spec_two_team.md 6.2 (A);
  twoteam/behaviour_spec_two_team.md 2.9 (A)): it watches every torpedo closing on it
  faster than 0.1 m/s (`CLOSING_MIN`) at any distance up to the visibility, counted as at
  least 10 m and at most 600 m (`VIS_MIN`, `VIS_MAX`); there is no shortest sighting
  distance and no near-miss distance. The mean time to notice one is 30 s (`NOTICE_TIME`) ×
  (distance ÷ visibility) ÷ daylight × (1 + sea state) (`notice_rate`: about 15 s at 300 m
  in clear daylight and a calm sea, very long at night), × 1/0.4 on a ship busy with
  contacts (hunting, or holding a hostile ship, boat or aircraft; `BUSY_SHARE`). The light is
  the scene's daylight alone (sky and sun or moon; star shells, fires and searchlights do not
  count), held between `LIGHT_FLOOR` = 0.0001 and 1 (6.2 (A): the floor 0.0001 of full daylight, the light capped at 1; at the floor a torpedo at 300 m in 600 m visibility in a calm takes about 150 000 s on average, so on a dark night it is effectively never seen). Only
  the `T_I` family (`TorpedoFamily::visible_track`) is ever seen; every other type, the
  electric ones included, is never seen and never dodged (6.2 (A); behaviour_spec 2.9 (A)).
  A torpedo closing at its own speed from beyond the visibility is first seen
  where that rate summed over its run reaches the pair's one fixed exponential draw
  (`sight_distance` = vis × exp(−draw × 30 s × (1 + sea state) × speed ÷ (daylight × share ×
  vis)), *ours*: the closed form of the rule, rounds taken as continuous); at 40 kn in a
  calm sea by day a typical first sighting is about 200 m. Not modelled: the ×0.01 on a
  torpedo already dodged.
  `wake::sighted_torpedoes(state, ship)` lists the running `T_I` torpedoes a live
  ship (or surfaced boat) sees, with the closest approach, its time, a `threat` flag
  (passes within half the hull length + 30 m) and a `first` flag (seen for the first time
  this tick; a first sighting gives the escorts a contact, "Escorts", Torpedo alarm);
  `wake::dodge_side` is the rudder side away from it. The AI helmsmen put the rudder hard
  over away from the nearest threatening torpedo they see, at full speed (6.3 (A), "AI"). The drive (`TorpedoParams::propulsion` from the
  designation: `G7a` steam, `G7e`/`G7es` electric, `G7ut` turbine) still decides the
  visible surface wake (rendering).

**Open:** decoys and seeker search patterns;
external reserve transfer
(surfaced only); torpedo model path is the
whole library `.dat` (`UnitClass::model`), the torpedo's root node name is the class name
suffix; no event for a refused fire order.
