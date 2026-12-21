# TDC

## TDC

Module `tdc` (`src/crates/opensh-sim/src/tdc/`: `mod.rs` table, orders and tick;
`solve.rs` the firing solution, pure functions). One TDC per submarine; it runs after the
sensors each tick. Geometry is our own. Orders: `Command::Tdc(TdcCommand)`; the
player view carries `PlayerView::tdc` (`TdcView`: dials, AOB, solution for the selected
tube, torpedo speed) and each tube's own solution (`TubeView::solution`,
`tdc::tube_solutions`). `TdcCommand::TargetCourse` sets the target's true course directly
(the AOB follows).

**Target data.** Bearing (true), range, AOB and speed. The TDC stores the target's true
course, `course = bearing + 180° − AOB` (AOB signed, positive = the boat is on the
target's starboard side), so a new bearing changes the AOB and keeps the course (the AOB is
corrected as the optic moves, and other ships of a convoy on the same course get a
correct AOB). `Reset` clears range, speed and AOB and the lock;
torpedo settings stay.

**Targeting mode** (`TdcCommand::ManualTargeting`; the notepad page's expert / casual
button): the button switches the patrol's copy of the realism option `ManualTargetingSystem`
(`TdcConfig::manual_targeting`): expert sets it (`Estimate` refused), casual clears it. The
stored realism setting is not touched, so the realism percentage and the renown scaling
stay as they were; each mission load (a new mission, a loaded save) sets the copy back from
the setting (`SimState::set_realism`).
**Estimate range rounding:** `Estimate` stores the range rounded by `Tuning::estimate_range`
(`tuning::RangeRounding`, the profile's `[REPORTS] RangeSteps`: OAE and GWX 50 m to 1 km,
100 m to 2 km, 200 m to 4 km, 500 m to 9 km, 1 km to 12 km, 2 km beyond, to the nearest
step; stock empty = exact).

**Auto-update** (default on; `TdcCommand::AutoUpdate`): each tick the
believed relative position (bearing, range) moves by (target velocity − own velocity) × DT
and the range follows (without a range, 0, there is nothing to move). With the **optic input** on (default) the bearing is the optic's; off, it is
dead-reckoned too. *(Our model.)*

**Input switch** (`TdcCommand::ManualInput`; the data's command `Toggle_TDC_autoupdate`, OAE
Ctrl+T, the stock TDC page's `Autoupdate` check box, tooltip "Manual input on/off", and the
packs' type-56 switch dial, OAE "0-auto or 1-manuel"; `game/controls.md`,
`ui/hud/dials-and-tdc.md`): **manual** turns auto-update and optic input off, so the
target data hold what the player sets on the TDC page's dials; **auto** turns both on
again. *(That those dials turn only in manual is ours, `open-values.md`.)*

**Lock.** `Lock(target)` is accepted for a held sensor contact or a ship in plain sight
(`tdc::sight`), and drops when it is neither or dies. In plain sight: a live ship or
surfaced boat that can be a contact, within the drawn horizon from the boat's eye (bridge
5 m surfaced, else the raised periscope head clearing the water) and the target's highest
point (`coords::horizon_distance`), and, with realistic sensors, within the visibility at
both (the weather's, scaled at night as the drawn fog). So a ship the optic shows beyond
the watch's reach (the data's periscope `MaxRange`, 6000 m stock) can be locked though it
is never reported (*our choice*: the player locks what the optic draws).
`PlayerView::sighted` lists these for the pick. While locked, the bearing follows the target; range, course and
speed stay as they were. **Estimate.** `Estimate(target)` (the stations' card tick) takes
the held contact's true range, bearing, course and speed once, then auto-update
dead-reckons them; refused under the realism option `ManualTargetingSystem`
(`TdcConfig::manual_targeting`), where the player enters range, AOB and speed. Without the
tick the TDC keeps its previous (or zero) inputs.

**Solution.** Target speed 0 (after a reset): fire along the bearing ("point and shoot").
Otherwise the torpedo leaves the tube mouth (half the hull length ahead,
astern for a stern tube) on the launch heading, turns on the gyro circle (`TURN_RADIUS`,
95 m) onto its course and runs straight; the course meeting a target on constant course
and speed is found by fixed-point iteration (straight-line intercept from the end of the
turn, then the turn for the new course; converges in a few iterations). The solution has
the gyro angle, run distance and time, the predicted hit point, and flags for the gyro
limit (the loaded torpedo's dated limit, `LoadedTube::max_gyro`: 95° before 1941-05-01,
135° from then, replacing the class's `max_turn_angle`; `weapons/pistols-and-sightings.md`) and the speed setting's range. No solution if the torpedo cannot
catch the target; firing then goes along the bearing.

**Settings and fire.** Depth dial 0–25 m (starting at the `depth` of the torpedo class the boat carries most, set at
spawn once the boat's torpedoes load: 4 m in every set; `DEFAULT_DEPTH` 4 m without torpedoes;
the torpedo runs at ≥ 1 m, `weapons/firing-and-runs.md` "Fire"), speed setting, pistol I/M (see Weapons, "Pistols and
failures"),
single tube or salvo (tube bit mask; `Salvo(true)` with no salvo tubes takes the boat's
first `[Salvo]` preset, else the single tube; `TdcView::salvo_presets` and
`TdcView::salvo_preset()` give the knob its position), spread 0–20°, pattern dials (`PatternSettings`: straight run, leg,
first-turn side, second gyro angle, pattern angle; commands `StraightRun`, `PatternLeg`,
`PatternStarboard`, `SecondGyro`, `PatternAngle`; see Weapons, "Programmes"). `Fire`
launches through `weapons::fire`. Tubes whose doors are not open are ordered open together
first and the shots wait until the last is open (5 s from shut; Weapons, "Tube doors").
A salvo then fires its first tube at once and each further
tube of its room `SALVO_INTERVAL` = 3 s later, counted from the start of each eject, the
same for both rooms and every boat *(a fixed
rule, not data)*; each torpedo slides out over the boat's eject time and
starts its run at its end (Weapons, "Tube doors"); each torpedo gets its
tube's solution at its own launch tick plus its fan offset (n torpedoes evenly over the
spread, tube order = port to starboard). While it waits, its target data stay on the target
it was ordered at (`tdc::carry_pending`): the TDC's own while that holds the lock of the fire
order, else the order's, dead-reckoned from tick to tick (without a range the ordered bearing
stands), so a TDC turned to another target meanwhile does not redirect it (*our choice*).
Depth, speed, pistol, pattern and fan stay the order's. The bow and the stern room fire independently:
each room's shots are one interval apart, so a stern salvo may be ordered while a bow salvo
runs. A fire order while a salvo of the same room is running is refused;
`TdcState::salvo_pending` counts the torpedoes still to go; a dead boat's pending shots
are dropped.

**Tests:** `tdc::` unit tests (AOB, tubes, intercept, turn) and `tests/it/tdc.rs` (hits from
entered data, a stern tube, a moving boat with dead reckoning, a lock; manual targeting;
point and shoot; salvo timing and fan); `weapons::pattern` unit tests and `tests/it/weapons.rs`
(FaT ladder geometry per side and leg along the launch axis after a gyro turn, LuT zig-zag
headings and first leg, defaults, acoustic hit on a fast ship with a straight-runner
control, no homing on a slow ship); the plot's ladder test in `tdc/plot.rs` (far end half a
leg and one pattern turn radius past the straight run, the second turn back along the
launch axis).

**To check:** whether auto-update also propagates range and
bearing, what the lock gives at each realism setting, the default depth, pistol and speed
dials, the salvo interval, whether the solution accounts for the tube offset and the
gyro turn, and how a refused or impossible solution is shown.

**Notepad** (`tdc::notepad`, pure): `masthead_angle(mast, range)`,
`stadimeter_range(mast, α)` = mast / tan α, the reticle graduations (`reticle::
PERISCOPE_LOW` 1°/5°, `PERISCOPE_HIGH` 0.25°/1.25°, `UZO` 0.2°) and `read_reticle` (an
angle to a fraction of a mark), `Fix` (time, true bearing, range, own position) and
`track_from_fixes` (speed and course from two timed fixes, own motion removed), `aob` /
`course_from_aob` (the TDC's convention), `aob_matching_course` (AOB = 180° −
bearing on a parallel course). The game's notepad and stadimeter tool should call these
(they replace its own copies in `periscope.rs` / `tdc_panel.rs`).

**Attack plot** (`tdc::plot::attack_plot(state, boat)`, pure): the boat (position,
heading, speed), the TDC's bearing line to the believed range, the believed target
(position, course, speed, position at the hit), per firing tube (single, or the salvo's
tubes with their fan offsets, `tdc::fan_offset`) the solution, validity and the torpedo's
whole path as the simulation would run it with nothing in the way (gyro turn, straight
run, FaT ladder or LuT zig-zag with the TDC's pattern dials: `torpedo_path`, points
`PATH_SPACING` = 50 m apart; it builds the programme as a launch does, from the launch
heading and the gyro course, so a FaT's rungs lie along the launch axis, its first leg the
one nearer the gyro course, and an unset FaT straight run is 2500 m; see `weapons/firing-and-runs.md`,
"Programmes"), and the boat's running torpedoes with their path ahead (as
sound torpedoes). The game draws it on the attack map (red solution line, pattern
preview, target track).

**Tests** (real data, `tests/it/real_tdc.rs`): the manual attack on the slice merchant
(periscope depth; lock with bearing only; stadimeter fixes at 60 s and 120 s from the
data's mast height read to 0.025°; speed/course from the fixes; AOB rounded to 5°, speed
to 0.5 kn; fire tube 0 at 4 m, impact) hits on all three sets (stock: 2658 m / AOB 55° P /
7.5 kn measured vs 2674 m / 53° P / 8.0 kn true); with errors uniform within range ±10 %,
AOB ±10°, speed ±1 kn *(our band)* single shots hit 33/40 (stock), 23/40 (OAE, GWX: the
mods' armed merchant zig-zags between the fixes, so the estimate is off already); dated
failure rates per year with the data's G7a and G7e (impact, 4 m, 200 shots each): 26 %
(1939), 34 % (1940-04), 16 % (1940-10), 12 % (1941), 6 % (1942), inside the history
bands; the magnetic pistol at 8.5 m under a 7 m draught fails 100 % while torpedoes run
1.8 m deep, 10–14 % after.

