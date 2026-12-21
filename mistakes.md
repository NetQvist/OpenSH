# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-22 — rain, fog and clouds moved with the camera
- What happened: falling rain, snow and splashes slid along with the view, and in the free
  camera the fog layer and the cloud deck rose with the eye.
- Cause: rain was laid out in a box round the render origin and splashes on screen pixels;
  heights were read from the local y, though the origin moves with the view. The anchor test
  switched the falling rain off with a comment that it is drawn round the camera, so the
  fault was seen and stepped over.
- Fix: world-anchored boxes and squares (`StormUniforms::anchor`, `RainDrift`), heights from
  the sea (`eye_height`); the test now draws every weather and the particles, moves the
  origin up as well, and a second one turns the view.
- Prevention / migrated to: `instructions/code-conventions.md`, camera and world state.

### 2026-12-21 — parallel changes merged with duplicate doc rows and an unwired call
- What happened: after a round of changes built side by side, `game/sound.md` held two Music
  and two Ambience rows (one naming constants that no longer exist), `game/data-profile.md`
  the compression sentence twice, two docs went over the size caps, and the ship camera's
  keyed turning (`View::ship_keys`) had no caller, though `game/controls.md` described it.
- Cause: the merges resolved the doc hunks by keeping both sides; a change that needed one
  line in a file another change owned left that line for later, and nothing checked it.
- Fix: the stale rows removed, the sentence merged, the long sections moved to their own
  files (`rendering/effects/data-effect-choices.md`, `simulation/mission-script.md`), the
  call wired with its keys kept from other orders (`KeyMap::ship_camera_key`).
- Prevention / migrated to: after merging parallel changes, run `tools/doc_check.py` and
  search each touched doc table for repeated row heads; a change that leaves a call for
  another file to make lists it in its report, and the merge makes it.
- It happened again a round later: an auto-resolved merge doubled the Listener / Unit loops
  rows of `game/sound.md` and two rows of `audio/event-mapping.md` (the stale copies naming
  removed code), and three docs went over the caps. The prevention stands; make it a step of
  every merge, not of the review after it.

### 2026-12-21 — a new voice-limit rule took the beds the game starts silent
- What happened: stealing by loudness dropped or first took the ambience beds and the wind,
  which start at volume 0 and are raised by their switch steps; their owners kept the dead
  voice, so a bed stayed silent until the listening place changed, a unit loop until it left
  range and came back.
- Cause: the rule judged a voice by its first level, and only the sinking sound's owner
  checked whether its voice still played; the change was tested in the mixer alone.
- Fix: beds (non-positional ambience loops) are never taken and always get a place; the
  beds, the wind and the unit loops start again when their voice ended
  (`Audio::is_playing`); tests in the mixer and in `audio/loops.rs`.
- Prevention / migrated to: every owner that keeps a `VoiceId` checks `is_playing` before
  reusing it; a change to the voice limit runs the game-sound tests, not only the mixer's.

### 2026-12-21 — OAE's night light factor took the moon the wrong way
- What happened: the enemy's eyes saw least under a clear full moon and the same in every
  other night; the guide's distances (farthest under a full moon) were missed.
- Cause: the rule's value, which works in the factor's reciprocal, was handed to the eyes as
  the factor itself, though the file's own comments say a higher factor means less sight and
  its worked example lowers the factor under a full moon; and the night fog distance, which
  the file gives the crew, scaled the enemy's visibility too.
- Fix: `factors::light_weight` / `eye_light_factor` convert at the two ends (the eyes divide
  by the weight's reciprocal); the night fog distance now reaches the player's side only;
  `real_night_light` asserts the moon's direction and the guide bands that hold.
- Prevention / migrated to: read a value's direction from the data file's own comments and
  worked examples before building it, and check a new rule against the target it serves
  (here the pack's guide) in the same change.

### 2026-12-21 — a new switch in the middle of the registry shifted the rules page's labels
- What happened: an extra added between two existing switches, with no label or note line,
  moved every later switch onto its neighbour's line on the rules page and in the lobby; the
  last switch showed its raw name, and the lobby test failed.
- Cause: a switch's label and note are `SWITCH_LABELS` / `SWITCH_NOTES` + its place in
  `switches!`, so the order is part of the string ids; two parallel changes each added one.
- Fix: the new switch moved to the end of the registry, with its label and note in both
  string files; the rules-page test now checks that every switch has both lines in English
  and German.
- Prevention / migrated to: append new switches at the end of `switches!` and add their
  label and note lines in the same change; tests take a switch's label from its place in
  `Switch::ALL`, never a hand-counted offset (a parallel change that fixed the lobby test's
  offset by hand broke it again once merged).

### 2026-12-21 — the ship body change left the sinking-time tests failing
- What happened: after ships got a buoyant body, the history tests of sinking times failed:
  a liner hit twice forward lost in 65 s (history: about an hour), a Liberty and a large
  cargo ship lost to one torpedo, a deep-laden ore ship broken in two under in 9 s.
- Cause: the change set the static trim to the light ship's moment and built the body
  to match it, let the body's sections lose their buoyancy the moment a deck dipped (a
  runaway long before the static model's plunge), let the roll swing past the static list
  into a lever that fell away just past the deck edge, and put ships broken without hull
  halves on their own open hulk, which the torpedo hole and torn girder sink in seconds.
  The integration tests were not run.
- Fix: the displaced ship's moment to trim in both, decks closed until the loss, roll
  critically damped with the wall-sided lever up to the static capsize angle, a break
  motion for ships without halves; the halves' opening refitted to keep the C2's 61 s.
- Prevention / migrated to: a change to the flooding, the body or the loss runs the
  synthetic `damage::` integration tests before it is reported.

### 2026-12-20 — escort guns pointed straight up and seemed to fire high
- What happened: a surfaced boat saw escorts' barrels raised almost vertical while their
  rounds ran flat, and many rounds passed over the boat.
- Cause: a shot the mount's limits did not allow low was "raised" to a high-angle lob for
  the mount and the drawn gun, while the AI round flew its own flat solution; the shadow
  counted long stays as structure and started the line of fire at the trunnions below a
  tub's rim; the boat's target boxes left her deck casing out, so rounds over it missed.
- Fix: such a shot is held (`MountLimits::lay_in`), or laid at the lowest allowed
  elevation when that still reaches the target's top; the surface lay is corrected for the
  mount's height; thin triangles by width and the bores' height in the shadow; a casing box.
  Mounts whose firing windows leave a gap inside their arc (a forward gun barred from fire
  across the bow) could not train across it and stuck on one side; they now train across
  bearings only the windows close (`MountLimits::trainable`).
- Prevention / migrated to: `real_gunfire_destroyer_lays_on_a_surfaced_boat` checks every
  round leaves within a few degrees of its barrels, so the mount's lay and the round's
  cannot drift apart again.

### 2026-12-20 — torpedoes stalled at tube exit and overshot their depth
- What happened: torpedoes paused after sliding out. Fast shots from different tube rows
  could cross the selected depth while still pitched steeply.
- Cause: the run inherited only boat speed. The depth keeper allowed too little distance
  to level at the existing pitch rate.
- Fix: carry the axial slide speed into the run, split the exit tick and allow enough
  room for the pitch to return to level.
- Prevention / migrated to: the four-tube regression checks motion and depth every tick
  during a dive and a rise, including an eject time between ticks.

### 2026-12-20 — a damage field skipped in the save as "set each tick"
- What happened: every real save round trip failed in all three sets: the restored damage
  table had no boat rooms marked above the sea (`Row::dry`), the running one had them.
- Cause: the field was skipped as set anew each tick, but the hits and the repairs read it
  before the flooding step sets it, so the first tick after a load differed. The synthetic
  round trip had no submarine, so only the real-data runs saw it.
- Fix: the field is saved; `save/tests.rs` round-trips a boat whose fore rooms stand dry.
- Prevention / migrated to: before skipping a field as per-tick, check that nothing reads
  it earlier in the tick (`documentation/saves.md`, "Every field is saved unless skipped").

### 2026-12-20 — real-data tests left behind by rule changes
- What happened: five real-data tests failed after changes that were meant: the tooltip
  wait, the hull points from the data's record, the Faithful escort doctrine, the merchants'
  dodge of a sighted wake and the stock torpedo's reach.
- Cause: the changes were checked with the unit tests only; the real tests that measured
  the old rule (a girder share fitted to other hit points, a flank run, a tooltip drawn at
  once, a steam torpedo at an alert merchant) were not run or refitted.
- Fix: the girder share refitted to the record's hit points, the hunt test made
  doctrine-aware with a Hard variant, the office test rests the pointer, the manual attack
  fires the electric torpedo, the reach default is stock's record.
- Prevention / migrated to: a change to a rule runs the real-data areas that measure it
  (`instructions/test-runs.md`).

### 2026-12-20 — jitter in moving reflections
- What happened: rejecting more temporal history reduced trails but made the
  sun path flicker more on a pan. Extending stationary history also slowed
  fine-edge convergence in the supersampling test.
- Cause: a single jittered highlight is a noisy estimate of the reflected sky.
- Fix: use the neighbourhood mean for the stale share and adjust the static
  sample weight separately.
- Prevention / migrated to: check both return error and frame variation on
  the same camera path, plus the existing supersampled edge test.

### 2026-12-20 — sky showing below a wave during a crossing
- What happened: a few frames exposed sky and a dark hull strip beneath a crest.
- Cause: a flat camera split disagreed with the sloping mesh at the near plane.
- Fix: share the local wave tangent between clipping, shading and tint. Keep
  ray elevation independent of the slope.
- Prevention / migrated to: the crossing replay in `instructions/rendering.md`
  and the tilted surface case in the waterline cut test.

### 2026-12-20 — contact shading without a measured waterline
- What happened: a stopped generic hull changed the open sea in the GPU test.
- Cause: the first contact pass treated the fallback wake outline as a measured hull.
- Fix: supply the narrow band only for model cuts. Clear the side samples otherwise.
- Prevention / migrated to: the two hull-water GPU cases check the generic wake
  and the measured sides separately. See `instructions/rendering.md`.

### 2026-12-19 — destroyers sank themselves and lost boats that only ran ahead
- What happened: in `real_asw_kill` only 52 of 132 cases sank the boat. At 30 m a
  destroyer set its charges near the surface and sank on its own blasts. A boat running at
  4 kn or more escaped: the patterns fell 80–330 m off and the destroyer lost her and gave up.
- Cause: the escort rules were followed to the letter. The settings spread from the surface
  with no own-ship floor and the K-guns threw to any side distance. The lead point ignored
  the run time and the charges' sink time. A lost contact's speed bled to a stop within
  seconds. A hydrophone fix had no course. Runs and searches went at speeds that left the
  early sonars deaf. The reacquiring escort drove into the sonar's blind cone over the boat.
  The racks dropped at random over a 200 m window.
- Fix: settings and throws clear of her own hull from the charge data, a lead point at
  arrival plus sink time, the attacked track reckoned straight on, a course from two
  datums, flank runs committed to the track, reacquiring in a band inside the sonar's beam,
  and the racks' stick centred on the aim. All marked *ours*.
- Prevention / migrated to: `real_asw_kill` (all sets, years, depths and speeds). Check a
  spec-faithful AI against an outcome test, not only the spec's own numbers.

### 2026-12-19 — bright twilight water lifted with deep shadows
- What happened: the first shadow adjustment lifted stock water at dusk from
  about 69 to 83 display levels near the camera.
- Cause: a broad luminance shoulder kept adding light into already bright water.
- Fix: narrow the shoulder and roll off the extra gain with squared luminance.
- Prevention / migrated to: compare bright twilight water alongside dark water
  across sets as described in `instructions/rendering.md`.

### 2026-12-19 — half steps in dark water
- What happened: a flat 7.5/255 grey tint failed the equal-share check for codes 7 and 8.
- Cause: the first dither left rounding to the output conversion after a transfer
  function round trip. The readback did not preserve the intended proportions.
- Fix: choose between the two neighbouring display codes explicitly before writing
  the SDR scene. A fixed per-pixel threshold keeps repeats identical.
- Prevention / migrated to: `gpu_under_water_dark_tint_preserves_fractional_steps_and_black`
  and `instructions/rendering.md`, "Dark gradients".

### 2026-12-19 — a man walked through the control room at every mission start
- What happened: on starting a mission one interior figure glided through the control room
  (arms out) and vanished.
- Cause: the first frames carry no living men per compartment (the crew is not in the
  game's state yet), so every seat counted as manned; when the count came, the second
  seat of the radio room (radio and sound man share a compartment) walked off to the
  set's entry. The data's only walking clip leaves the arms at the T-pose width.
- Fix: `CrewTimeline::catch_up` places every man at once (`Walk::Unset`) on the first
  cues that know the crew. Walks keep the clip's legs and take a standing pose's upper
  body (`walk::graft`), so the arms hang.
- Prevention / migrated to: "no data yet" is not a state change; the first real value
  places, later changes animate.

### 2026-12-19 — mission units placed where they entered, not where they are at the start
- What happened: OAE's Narvik single mission started with the nearest British ship 9.8 km
  from the boat and the two fleets far apart; the original starts 1.9 km off with the
  battle joined.
- Cause: a `GameEntryTime` earlier than the start on the start day was read only as "in
  play from the start"; the units spawned at their entry positions, 25..35 minutes behind.
- Fix: `mission::head_start` dead-reckons such units along their routes to the start
  (every mission of every set; stock 38, OAE 19, GWX 145 units).
- Prevention / migrated to: when reading a time window key, check both sides of the
  start (later: wait; earlier: head start).

### 2026-12-19 — a turret's training sector sorted into its opposite
- What happened: a Bismarck turret was drawn trained aft into the bridge, a British
  battleship's aft turret trained forward and fired through its own superstructure, port
  secondaries fired at targets across the ship; a director limited to the forward sector
  was drawn with the aft sector.
- Cause: the model assembly sorted `obj_Turret.Traverse` min and max into ascending order
  (`210..150` became `150..210`, the opposite sector), the drawn rigs re-aimed on their own
  from the ship's origin instead of the simulation's mount, and nothing read the
  `obj_Turret.Fire[]` windows for ships or looked at the ship's own geometry.
- Fix: `Turret::traverse` keeps the data's order; the simulation's mounts carry limits
  (arc, `Fire[]` windows, a shadow table from the model; ours) and bearings from the
  mount's pivot, and the drawn guns keep to the same limits.
- Prevention / migrated to: a pair of limits that may wrap is never sorted; the drawn and
  simulated limits come from one function (`guns::limits`), so they cannot disagree.

### 2026-12-19 — pack ships drawn and armed with one gun per mount group
- What happened: GWX battleships showed empty barbettes (one of four main turrets) and
  fired one gun per group; no AI ship ever fired at a hostile ship.
- Cause: the model assembly and `GunLibrary::unit_guns` both read one `.eqp` entry as one
  mount, but the packs give a group of mounts one name; the AI target choice only ever
  wanted surfaced boats, short of the spec's 5.1 preference list.
- Fix: an entry fills every mount point of its name (`unit::mount_count` for the guns and
  ships' searchlights); AI guns choose among held hostile contacts by 5.1's preferences.
- Prevention / migrated to: check a pack unit's mount names against its `.eqp` in the
  viewer (all three sets) when touching unit assembly (guns, searchlights and
  ASW launchers).

### 2026-12-19 — sharp submerged sun at depth
- What happened: the first narrower sun still showed individual wave facets 50 m down.
- Cause: the game tables have zero diffuse depth falloff. Widening the beam only
  linearly with distance left its centre too bright against the scattered light.
- Fix: include the squared optical path in both the beam width and image attenuation.
- Prevention / migrated to: compare straight up at all four depths in each set and
  check the peak with `gpu_under_water_window_and_shaft_stability`.

### 2026-12-19 — missing glitter without weather
- What happened: a synthetic clear sky produced almost no direct reflection of the sun.
- Cause: the glare limit used the weather horizon, which is zero without a weather block.
- Fix: take the horizon from the sky's haze band when the weather supplies no measurement.
- Prevention / migrated to: `gpu_data_sky_wave_glitter_follows_the_sun` compares the mirror
  bearing and a cross-sun view over a plain reflection texture.

### 2026-12-19 — side of a contact shadow in a downward view
- What happened: the directional test expected the dark side of the fitting on the opposite side.
- Cause: the test assumed that screen right followed world positive X.
- Fix: derive the light directions from the camera rotation.
- Prevention / migrated to: use the screen basis when asserting a left or right pixel difference.

### 2026-12-19 — too sharp a reflection across the saddle tanks
- What happened: the first wet-paint pass left a narrow bright stripe along the curved tank.
- Cause: the wash used the rain film's smooth finish across the whole painted surface.
- Fix: broaden the highlight and vary roughness with the existing paint texture.
- Prevention / migrated to: check paint in side light and at a grazing angle, including
  the dark hulls in OAE and GWX.

### 2026-12-19 — cloud shapes followed the moving eye
- What happened: moving the camera changed the cloud banks and their shadows in frozen weather.
- Cause: the coverage texture followed the eye while the billows used world coordinates.
  Changes to the march step count also disturbed edges during turns.
- Fix: sample the layer and noise in the same wind-driven world space and keep the step
  count steady across slow and fast turns.
- Prevention / migrated to: test fixed sunlight rays in
  `gpu_clouds_camera_motion_keeps_the_same_world_columns` and a return pan in
  `gpu_clouds_panning_back_recovers_the_same_data_sky`.

### 2026-12-19 — a full run found stress and real-data tests stale for several commits
- What happened: of the 12 opensh-sim failures in the full run after round 9, 9 already failed before it
  (stale expectations: the leak time, the ping interval, the default sea state, the boat's
  noise against the detection model, a save comparison without the load resets), and an
  enemy sonar's look at the boat was left unsaved ("the next round fills it") although the
  pings heard between its rounds read it, so a resumed game and a resync differed.
- Cause: the stress tests are run only in the full run; a state was skipped in saves on the
  assumption that it is re-made before anything reads it.
- Fix: the looks are saved; each test follows the rule it checks.
- Prevention / migrated to: a state skipped in saves must be either re-made before its first
  read or listed in `SimState::apply_load_resets`; after a rule change run the stress tests
  of the area (`tools/test.py area <area> --slow`). Two worktrees must never share one
  `CARGO_TARGET_DIR`: the same crate at two paths gets the same artifact names and one
  worktree's build is then taken as fresh for the other.

### 2026-12-19 — stack overflow on DX12
- What happened: `opensh --backend dx12` (debug) died with `STATUS_STACK_OVERFLOW` while
  the NVIDIA D3D12 driver created the device.
- Cause: our own debug frames on the main thread (`main` ~420 KB, the worker scope ~240 KB,
  `start_workers` ~120 KB) left almost nothing of Windows' 1 MB stack; Vulkan just fit.
- Fix: `build.rs` in `opensh` and `opensh-viewer` links an 8 MB main-thread stack on Windows.
- Prevention / migrated to: `documentation/building.md`, "Main-thread stack". Large values
  held by value in `main`/`shell::run` should be boxed when next touched.

### 2026-12-19 — repeating relief near the cloud horizon
- What happened: the first turbulence pass drew spokes in stock overcast near the horizon.
- Cause: a flat slice through the noise repeated the same lit pockets every base tile.
- Fix: take an oblique slice varying over the macro tile and fade the relief in distant fog.
- Prevention / migrated to: include the horizon when inspecting low cloud in the bridge view.

### 2026-12-19 — water on a surfacing deck
- A matched storm still also showed a peak beside the casing. A trough pulled the
  sea down while the water map still joined it to the deck. Limit the extra lift
  to one film depth (`a_draining_sheet_detaches_over_a_deep_trough`).
- What happened: a slow rise left the sheet below the deck, and a passing wave put foam
  on the dry centre of the casing.
- Cause: the sheet's height faded with its whiteness, and the overflow ramp began 0.5 m
  below the lip.
- Fix: fade the height only in the last 3–6 cm of draining water and begin the foam
  within 0.1 m of overtopping.
- Prevention / migrated to: the slow-rise test and the new dry, awash and submerged
  crest checks in `hullwater/tests.rs`.

### 2026-12-19 — quay walls landed without a soak, and a slow builder froze the game
- What happened: the quay and pier walls (`quays.rs`) went in with unit and real-data tests
  only. The stock 1942 soak's boat then ran into a harbour platform at Brest at 13 kn and was
  lost after 4 minutes (the soak pilot plans over the sea floor, which shows water under the
  platforms), and OAE's big harbours took 10–19 minutes to build while the simulation waited
  (Brest 1139 s, Lorient 563 s: a pairwise join of millions of segments).
- Cause: no soak and no timing of the largest harbour of every set before the commit.
- Fix: the pilot's clear-course test sees the walls; the join uses a grid of segment ends and
  the inside test bands of z (Brest 17 s, Lorient 3–5 s).
- Prevention / migrated to: before committing anything the soak's boat meets (world
  geometry, collisions), run the stock and OAE soak from Brest and time the largest set's
  harbour.

### 2026-12-19 — a blow per closing tick turned one ram into dozens of large blows
- What happened: with every closing tick a new collision blow (6.18 round 9), one ram gave
  20 large blows, a glancing blow did more than a beam-on one, a hand-built boat was lost to
  35-45 repeat blows, and the real-data tests failed in the gate.
- Cause: the closing speed was taken at the hulls' centres without the boat's sway or the
  turn, and the bounce and its energy treated each hull as free along the normal, while a
  ship can move only along her heading; so the pair seemed to close again every tick and
  each "bounce" counted energy the push never took. Only the synthetic tests were run before
  handing over.
- Fix: the closing speed, the push and the energy are taken at the contact point with each
  hull's own ways of answering (way and turn; a boat's sway and heave too).
- Prevention / migrated to: when a rule makes something repeat per tick, run the real-data
  tests of that area on all three sets before handing over, and count the repeats per event.

### 2026-12-21 — a rate test lost its premise to the escorts closing in
- What happened: `real_gunfire_slow_escort_rates` failed on OAE for several rounds (a 101.6 mm
  mount 3 rounds against a floor of 9, a 37 mm twin 113 against 120) and was carried as a
  known failure.
- Cause: the test sets the escort stopped broadside, but an escort that sees a surfaced boat
  closes on her; her turns took mounts out of their arcs for most of the run, and the floor
  assumes a mount fires from its first round to its last.
- Fix: the test holds the escort on her station every tick (position, heading, speed), as
  `engage` in the same file holds its ship; the measured rates in `simulation/guns-numbers.md`
  were taken again.
- Prevention / migrated to: a measurement test that needs a unit still holds it there every
  tick rather than ordering it; read a failing floor against the unit's motion before
  calling it a fitted bound.

### 2026-12-21 — the storm watch stood in its rest pose and nothing said so
- What happened: stock's storm watch was drawn in the T-pose body with hands and heads out of
  place, and a probe of its clips "passed" in 0.00 s.
- Cause: the bodies number their sockets and the clips are made for one of them, but every man
  wore the same body; the posed copy then had fewer submeshes than the drawn one, and
  `CrewInstances::attach` refuses a mismatch without a word. The probe passed because
  `OPENSH_DATA` was unset and real-data tests skip silently.
- Fix: a storm post's man wears the body his clips fit; sockets are matched without the number.
- Prevention / migrated to: look at a still of every watch and clothing a set has
  (`tools/frame_review.py`); a real-data test that ends in no time has not run, so check the
  `OPENSH_DATA*` variables first.
