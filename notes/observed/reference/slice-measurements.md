# Black-box test sheet: measurements for the vertical slice

| | |
|-|-|
| **Status** | Procedure sheet (no results yet); result tables below are to be filled in |
| **Provenance** | Written 2026-12-11 from the manual notes (`notes/manual/controls.md`, `notes/manual/player-interface.md`, `notes/manual/officer-orders.md`, `notes/manual/torpedoes.md`, `notes/manual/torpedo-attacks.md`, `notes/manual/uboat-types.md`), `notes/content/rules/realism.md` and the HUD/station observations (`../ui/hud.md`, `../ui/stations.md`). Results are "user observation (date)". |

## Priority (all optional)
OpenSH runs on the config-file values plus documented guesses (`documentation/simulation/physics-validation.md`,
"To measure" lists); every measurement here only replaces a guess. If you have time for a
few, these change the play most, in order:
1. **Crash dive**: time from surfaced at standard speed to periscope depth (item 5).
2. **Turning circle** at flank, hard rudder, surfaced (item 3).
3. **Merchant sinking**: hits needed and time from first hit to sunk, small merchant (item 8).
4. **Torpedo reload** time of one bow tube, realistic reload on (item 6).
5. **First sighting range** of a merchant in clear daylight (item 7).

A single screenshot pair or a rough stopwatch time is already useful.

## Purpose
OpenSH's first vertical slice is one Type VIIC, one merchant and torpedoes. We need measured
numbers from the original to tune: engine response, turning, diving, torpedo run behaviour,
detection range and sinking. Play the original yourself, follow the procedures, take
screenshots, fill in the tables. Nothing here needs any file access beyond the game's own
screenshot folder (`instructions/original-install.md`).

## Install state to record (once, at the top of your results)
- Data set: stock / OAE / GWX (the file `../README.md` of this folder says what was used so far).
  **Do stock first**; repeat the short items (1, 3, 5, 6) on OAE/GWX only if asked.
- Game version (main menu), resolution, with the compatibility fix or not, date.
- Boat: Type VIIC (not VIIC/41), crew full, default officers, no damage.

## Fixed realism setup
Use the custom difficulty screen (career) or the single-mission difficulty screen and set:

| Option | Setting | Why |
|--------|---------|-----|
| Limited batteries | **off** | battery drain must not cap the submerged top speed or end a run |
| Limited O2 / compressed air / fuel | **off** | no interruptions; compressed air could change dive times |
| Realistic vulnerability | on | sinking numbers should match normal play |
| Realistic ship sinking time | **on** for item 8 (record both if cheap) | sinking duration depends on it |
| Realistic repair time | off | irrelevant here |
| Manual targeting system | **off** | fewer clicks; firing timing unaffected |
| No map contact update | **off** | the map then shows ranges for item 7 |
| Realistic sensors | **on** for item 7; otherwise leave on | detection range needs the real model |
| Dud torpedoes | **off** | no random duds in items 6 and 8 |
| Realistic reload | **on** for the reload time in item 6 (record also with it off) | the two differ by design |
| No event camera | on or off, but **no event camera pop-ups** if possible (`V`/`/` closes it) | keeps screenshots clean |
| No external view / no stabilise view / no noise meter / officer assist | any, but write them down | |

Write down the realism percentage shown. Keep the settings identical for the whole sheet.

## Time compression and clock
- Use **x1** for every timing (compression buttons or numpad `-`/`+`; the readout at the
  right edge of the bottom strip is tiny, so also confirm that a minute on the game clock
  equals a real minute).
- The in-game clock is a 24-hour `HH:MM` readout (bottom right of the bottom strip): the
  resolution is **one minute**, too coarse for most items. So time with one of:
  1. **Screen video** (preferred): record the whole run with the clock, gauges and a visible
     real-time stopwatch (phone or second window). Read times to about 0.5 s from the video.
  2. **Screenshots**: file names carry the real time to the second. At x1 game time equals
     real time, so the file-name times give the intervals. Take a screenshot at start and end
     of each phase (see per item); `PrintScreen` (game's own screenshot key) is fine.
  3. A stopwatch you start and stop yourself (accuracy about 1 s; repeat 3 times and average).
- For long phases (item 8, item 7 approach) the clock minute is enough.
- Pause (`Backspace` or `Delete`, see `notes/manual/controls.md`) between procedures; never measure while
  paused.

## Setup: calm daylight scenario with one Type VIIC and one merchant
Preferred (reproducible): the **mission editor** (`notes/manual/mission-editor/*.md`), saving
a user mission in the single-missions folder:
1. New mission, Single Player. Start date mid-1941 (VIIC and the merchant both exist). Start
   time **12:00** (day); a second copy at **22:30** or **04:00** for the night part of item 7.
2. Weather: Clouds none or low, Precipitation none, Fog none, **Wind speed 0 to 2 m/s**,
   all variation drop-downs at the smallest setting, Weather Changing Interval at the
   maximum (96 h). Calm sea matters most: wave motion disturbs speed and depth readings.
3. Place one Type VIIC (human controlled) in open ocean far from land and shipping lanes.
   Optional second copy with the player boat surfaced and a depth of sea at least 300 m.
4. Place **one merchant** (a medium cargo ship; note the class name from the recognition
   manual, `N`) 8 km or more away on a collision-free straight course at its normal speed,
   no waypoints, no escorts, no other units. Two variants: (a) crossing, 90 degree angle on
   the bow, used for item 8; (b) heading straight for the boat, used for item 7. Save both.
5. Mission objective: anything simple (the editor requires one).
Because the campaign engine runs under every mission (`notes/manual/mission-editor/overview.md`), other
traffic may appear: if so, restart or move the boat away. Use the free camera (`F12`) or the
map to confirm nothing else is near.

Fallback if the editor is not usable: a single mission with a single boat in good weather,
and `Esc` > restart as needed. Record the mission's name only by description, and the
weather values you can read from the game.

General rules for all items: calm sea, boat undamaged, no silent running (`Z` off), engines
in standard mode (not recharge), snorkel down, no orders to the crew (officer menus) apart
from the ones listed. Re-load the mission between items if the boat is damaged.

## How to read the instruments
(Layout: `notes/observed/ui/hud.md`; quick controls panel at the bottom right.)
- **Speed**: engine telegraph readout `N Kts` under the dial (the dial itself shows the
  ordered step; the readout shows actual speed). Switch the section with its button at
  the lower left to the knotmeter if you want a numeric request. Include the readout in
  every screenshot.
- **Heading**: compass readout (degrees; the card rotates). **Rudder**: readout `N Port` /
  `N Stbd` under the compass; the rudder indicator can be shown instead with the section
  button.
- **Depth**: fine depth meter (0-25 m) with a readout `N m`; switch to the gross meter for
  deeper than 25 m. The meter shows the **keel** depth (about 4 m when surfaced).
- Attack map (TDC, `F6`) and navigation map (`F5`) show positions and scale; the navigation
  map has a scale bar (km) and grid squares.
Open the quick controls so that **the speed, heading and depth readouts are all visible in
every screenshot** together with the clock. They are in the bottom strip on all station
screens except orders.

## Procedures

Notation: "ahead steps" are `1` slow, `2` 1/3, `3` standard, `4` full, `5` flank; "back steps"
`6` slow, `7` 1/3, `8` standard, `9` emergency; `` ` `` all stop (`notes/manual/controls.md`). Take 3
repetitions of every timing unless stated.

### 1. Acceleration and top speeds
Surfaced (diesel), heading steady (rudder amidships `'`):
1. Start at **all stop**, speed 0.0 kt (screenshot "1a-stop"). Press `4` (ahead full) and start
   the stopwatch / video marker.
2. Read speed each 10 s on video, or take screenshots every 10 s for the first minute, then
   every 30 s until the speed no longer rises for 2 min. Record time to **90 %** of the
   final speed and time to the final speed (screenshot "1b-full-reached").
3. **Top speed per step**: from the last state, order each step in turn (`1`, `2`, `3`, `4`,
   `5`), wait until the speed is stable for 2 min, screenshot the stable speed. Also `6`,
   `7`, `8`, `9` from stop (reverse) if practical: stop between each.
4. Repeat 2 with **flank** (`5`) from stop: time to 90 % and final speed.
Submerged (electric): dive to 30 m and hold (`A`), then repeat steps 1-4 (steps 1-3 for the
forward steps, back steps if practical). Note when the readout does not reach the step
(electric motors limit).
Table (one row per step, per mode):

| Mode | Order | Stable speed (kt) | t to 90 % (s) | Data set | Date |
|------|-------|-------------------|---------------|----------|------|
| surfaced | ahead slow | | | | |
| surfaced | ahead 1/3 | | | | |
| surfaced | ahead standard | | | | |
| surfaced | ahead full | | | | |
| surfaced | ahead flank | | | | |
| surfaced | back slow / 1/3 / standard / emergency | | | | |
| submerged | the same nine steps | | | | |

### 2. Deceleration
1. Surfaced, at full speed (stable). Press `` ` `` (all stop) and start timing. Screenshot at
   0 s and each 10 s (or video).
2. Time until the readout is below **1 kt** (note also when it reads 0). Repeat from flank
   and from standard. Also once from full with an immediate back emergency `9` (time to 0 kt,
   then release with `` ` ``; it must not move astern).
3. Submerged (30 m): the same from full.

| Start | Order | t to < 1 kt (s) | t to 0 (s) | Data set | Date |
|-------|-------|-----------------|------------|----------|------|

### 3. Turning (rate and circle)
1. Surfaced, steady at the step under test, rudder amidships. Open the **navigation map**
   (`F5`) first, centre it on the boat and note its scale bar. Return to a view with the
   heading readout.
2. Press `]` (hard to starboard) and start timing with the heading in the screenshot. Heading
   is the compass readout: log the time at which it has gone 90, 180, 270 and 360 degrees
   (video; or take the screenshots at about 10 s intervals). Time for **360 degrees**.
3. Circle diameter: before pressing `]` take a navigation map screenshot (boat position, the
   track if drawn); after one full turn take another at the same zoom. Better: with the
   free camera or map note the boat track as drawn. Estimate diameter by the scale bar. As a
   cross-check use *diameter = speed x t360 / pi* with the speed from the readout (the turn
   loses speed; note the speed at the end of the turn).
4. Repeat with `[` (port) once to see if it is symmetric.
5. Steps: surfaced at **full** and at **standard**; once at **slow**; submerged at periscope
   depth (`P`), standard and full as far as the electric motors go.

| Depth state | Speed step / actual kt at start / end | t 360 (s) | Diameter (m) | Data set | Date |
|-------------|----------------------------------------|-----------|--------------|----------|------|

### 4. Rudder
1. Surfaced, ahead standard, rudder amidships; the rudder readout (or indicator) visible.
2. Press `]` and start timing; time to the rudder reading its maximum (value in degrees if
   shown). Then press `'` and time back to 0. Repeat with `[`. If only a text value is
   shown, note whether it changes in steps.
3. Also try clicking the rudder indicator at half deflection and note what the rate is (turn
   rate versus the setting, `notes/manual/player-interface.md`: it should run until countermanded).

| Move | t (s) | End value | Data set | Date |
|------|-------|-----------|----------|------|

### 5. Diving and surfacing
Use ahead standard (`3`) unless stated; calm sea; depth meter and readout visible in all.
1. **Normal dive to periscope depth**: surfaced, standard, press `P`. Time to a stable
   periscope depth; record the depth that holds (the depth readout and whether the pointer
   sits on the periscope mark). Repeat at ahead slow and at all stop (the manual says it
   works without speed).
2. **Crash dive**: surfaced, standard (or full), press `C`; the order is a dive to 70 m at
   flank (`notes/manual/officer-orders.md`). Screenshot at 10 s intervals; time to 10 m (about periscope
   depth), 25 m, 50 m and 70 m, and the speed at each point. Maximum speed reached while
   diving.
3. **Depth changes while submerged**: from periscope depth press `D` or click the gross
   meter at 50 m; time until 50 m is reached and held, then to 100 m. Record the maximum
   rate (m/s) between, and the overshoot (deepest value before settling). Repeat at ahead
   slow and ahead full.
4. **Surfacing**: from 50 m at standard press `S`; time until depth reads 4 m (keel) and
   until the speed readout switches to the diesel values. Also `E` (emergency surface)
   once from 50 m.
5. Depth limits: do **not** go below the green band end. (Optional: reading of the green
   and red marks on the gross meter, screenshot.)

| Manoeuvre | Start speed | End depth (m) | t (s) | Max speed (kt) | Data set | Date |
|-----------|-------------|---------------|-------|----------------|----------|------|

### 6. Torpedoes
Setup: surfaced or at periscope depth, no target; a torpedo run is visible on the attack
map and in the external or free camera (`F12`). Torpedo speed setting on the TDC: slow, medium,
fast (the steam torpedo's speed settings, `notes/manual/torpedoes.md`; some boats/dates only have the
electric type: record which types you have). Gyro angle 0, depth 4 m (record).
1. **Run time and length**: fire one torpedo at each speed setting (`F6`, set speed, press
   `Return`) along a fixed heading (note the boat's heading), start timing at "Firing tube"
   in the log. Watch from the free camera or the attack map: note when the torpedo stops
   (wake ends, or a log report). Record time to end of run and the end position (if the
   plot shows it, the distance from the boat via the map scale; otherwise compute speed x
   time, with speed from the TDC value). Screenshots: at launch, mid-run, end of run.
2. **Reload time** of one tube: after firing, watch the tube lamp (red/orange while
   reloading, then green) and the log. Time from firing to lamp green, with **Realistic
   reload on** and again **off**. Note the crew state (battle stations, no silent running).
   Also the time to open the tube door (`Q`) and to close it (`W`).
3. **Minimum arming distance**: use the merchant on a collision course and let it come to
   the boat; at about 50 m, 100 m, 200 m and 400 m range (read from the attack map or
   periscope range) fire one torpedo with **impact pistol** at each (re-load the mission
   between shots; the merchant approaching head-on, track perpendicular from a standstill
   boat is also fine). Record "detonated / ran under / hit without exploding" and the range
   read just before firing. The smallest range that gives a detonation is the upper bound
   of the arming distance. A message "dud" or no explosion at close range counts as a
   result. Also once with the magnetic pistol (`M`) at the same ranges.
4. **Firing depth limit**: go to increasing depth (periscope depth, 20 m, 40 m, 60 m, 100 m)
   and try to fire: record the deepest depth at which the tube opens / the torpedo fires
   and the message you get when it does not.
5. **Salvo**: optional, one salvo of 2 at the spread setting 5 degrees: interval between launches.

| Test | Setting | Result (time / distance / depth) | Data set | Date |
|------|---------|-----------------------------------|----------|------|

### 7. Detection
Scenario variant (b): merchant heading straight for the boat, boat stopped surfaced; also run
it at standard speed; the boat on a bridge/UZO view or in the command room, as played
normally. Weather calm, visibility good.
1. Keep the navigation/attack map open at a fixed zoom, with the message log visible. When
   the first **spotted / contact** report appears (log text with role code, e.g. a lookout
   report), take a screenshot immediately; read the **range** to the merchant from the map
   (scale bar) or by selecting the contact on the attack map. Record the range, bearing
   and the log line.
2. Repeat 3 times with different bearings (merchant coming from the bow / abeam / stern).
   Also time (clock) from the first report to the first hydrophone report if any.
3. Repeat at **dusk** (start time about 19:30 on a mid-year date) and **night** (23:00),
   realistic sensors on: first report range. Optional: with fog or rain once.
4. Repeat submerged at periscope depth (periscope up, `O`/`F3`): the range at which you
   first see the ship in the periscope image, and the hydrophone contact range (`H`).
Take a screenshot of the first report each time.

| Time of day | Weather | Boat state | Merchant bearing | First report range (km) | Report text | Data set | Date |
|-------------|---------|------------|------------------|-------------------------|-------------|----------|------|

### 8. Damage and sinking
Use the crossing variant (a) with the merchant on a steady course at its speed; solve it by
the book (periscope / attack map; manual targeting off). Record the **class** and size of
the merchant from the recognition manual (`N`) and whether it carries cargo/escort.
1. Fire **one** torpedo at a time, aimed amidships, depth set to the recognised draft (record
   it) and the same pistol each time (impact first, then the magnetic one in a separate
   run). Take a screenshot at the moment of each hit (log "hit"/explosion report, event
   camera allowed).
2. Count **hits to sink**; note after each hit: speed of the merchant (does it slow or stop?),
   trim (bow / stern down, list to port / starboard), fire, and whether it still returns
   fire or turns. Screenshot every 30 s from the first hit, with the clock visible. Record
   time (clock minute plus screenshots' real times) from the first hit until the ship is
   gone (sunk message in the log).
3. Describe how it sinks: which end goes down first, list angle, if it breaks in two, its
   plume of smoke. Repeat for a second run with a different aiming point (bow / stern)
   and note the difference. Repeat with **realistic ship sinking time off and on**.
4. Hits that do not sink: note "damaged" status text in the recognition notepad / log. Also
   a hit with a deliberately **deep** setting (e.g. 10 m) to see misses.

| Hit # | Aim point | Pistol / depth | Effect (speed, trim, fire) | Time from first hit (s) | Sunk? | Class | Data set | Date |
|-------|-----------|----------------|-----------------------------|--------------------------|-------|-------|----------|------|

## How to send results
- Take screenshots with the game's own screenshot key into its normal screenshot folder, as
  usual. Name nothing by hand; the time stamps in the file names are the evidence.
- Keep your video recordings of timed runs (if you made them) outside the repository.
- Tell the coordinator (the assistant in the repository session) when you are done, and give:
  the install state, the realism settings used, your table values and a list of the
  screenshot times belonging to each item (the file name time stamps are enough).
- The coordinator copies the screenshots out of the install, converts them to JPG into the
  gitignored `tools/local/observations/<date>/slice/` and deletes the temporary copy
  (`instructions/original-install.md`), then folds the numbers into this file and the rules
  notes. Do not copy or move files out of the install yourself.
- If anything is odd (a number that changes between repeats, a station you cannot reach), say
  so; that is also a result.
