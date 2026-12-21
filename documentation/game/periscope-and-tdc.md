# Game: periscope and TDC

## Periscope and TDC

The attack stations (`opensh-hud/src/periscope.rs`, `tdc_panel.rs` with its drawing in `tdc_panel/draw.rs`,
`recognition_ui.rs`, all in `opensh-hud`). Drawn with the overlay canvas, plain and readable; the
art-styled panels come later.

**Optics** (`periscope::Optic`). Zoom levels and field angle are the data set's
(`data/Library/Cameras.dat`, `Optical.ZoomLevels`, `CameraParams.AngularAngle`), read at start (`profile::read_optics`, "Data profile");
the stock values below are the fallback (OAE: attack periscope 60°, observation 1.5/6×,
UZO 1/6.6×, binoculars 8× 90°; GWX: attack periscope 50.75°, UZO 7.1×, binoculars 8×). The
reticle marks and the stadimeter/speed-clock maths are the simulation's
(`opensh_sim::tdc::notepad`):

| Optic | Key | Zoom | Field at 1× | Reticle marks | Mask |
|---|---|---|---|---|---|
| attack periscope | F3 | 1.5× / 6× | 57.265° | 1° / 5°, high power 0.25° / 1.25° | circle |
| observation periscope | `O` | 1× / 4× | 57.265° | same | circle |
| UZO (surfaced only) | `U` | 7× | 57.265° | 0.2° / 1° | two eyepieces |
| bridge binoculars | `B`, F4 + Tab | 7× | 91.8° | cross | two eyepieces |

Geometry: the optic circle is centred, radius 0.36 × the screen height
(`periscope::optic_radius`; smaller, down to 0.26, when the screen is too narrow for the TDC
panel at its smallest scale beside it, e.g. 1024 × 768); the field
across its diameter is the field angle / magnification (Likely: the stock periscope
viewport is square at 4:3 and the angle spans it); the camera's vertical field of view is
derived from it (`periscope::fov_y`), so reticle marks, the lock pick and the stadimeter
use the camera's projection and read the same at 4:3, 16:9 and 21:9. Around the optic a
mask (opaque outside, a dark band inside the rim) is composited under the overlay
(`apply_mask`, one pass over the image). The optic shows a relative-bearing scale on top
(1°/5°/10° ticks as space allows, labels every 10°), the reticle (horizontal ruler with the
graduations, labels in degrees; ticks on the centre post for heights), the readout "BRG
true, REL relative, zoom" under it, brackets on the locked contact, and the stadimeter line
while measuring. Dark with a note when the periscope is lowered or out of action, or the
UZO is used submerged; a raised head under water shows the water (the under-water look)
with the note "periscope head under water" (`periscope::awash_note`; the sensor side,
`PeriscopeView::sees`, is blind then too). A dive takes the scope down once its head is
2 m under (`AUTO_LOWER_SUBMERGENCE`, while sinking), and the view goes black; held at a
depth, the scope can be raised again and shows the water. A mast moves over its tower's
`ext_time` ÷ (1 − its damage) (stock 10 s undamaged, twice that at half its hit points;
`simulation/sensors-periscopes-acoustic.md` Periscopes); a destroyed mast drops to housed at
once, the station stays dark as for a scope out of action, and the outside views no longer
draw that mast (`PeriscopeView::destroyed`, `rendering/periscope.md` Periscope masts). With a lock the optic follows the target (from the interpolated poses);
turning it is then ignored until unlocked.

**Engine-drawn reticle.** Which of the marks above the engine draws is the data set's
(`periscope::EngineReticle`, on every `Optic` of the set as `Optic::marks`): profile
`[OPTICS] EngineReticle` (`all`, `none`, or the parts `centre` (the centre line and post, or
the binoculars' cross), `graduations` (the ruler ticks and their numbers), `bearing` (the
relative-bearing scale and its pointer), `lock` (the brackets) and `stadimeter` (its line and
reading); `profile::engine_reticle`, "Data profile"). Stock draws all of them; OAE none (its
optic pages carry their own reticle art); GWX the centre cross and the stadimeter line
(its pages carry the graduations; *reference*). The readout under the optic and the notes
(blind, blurred, awash) always show. Missing key: all; a part name OpenSH does not know:
all, with a warning. On the data layout's pages the engine-drawn reticle and bearing strip
are bound to the stock pages' look only (`ui/hud/optics.md`), so the packs' pages
show their own art there in any case; on the stock pages the setting acts too
(`Hud::set_engine_reticle`): `centre` the centre lines, `graduations` the rulers and their
ticks of the periscope and UZO reticles. The layout pages have
no engine-drawn stadimeter line or bearing scale, so those two parts act on the overlay
HUD's optics only, as `lock` does.

**Target mark.** With assisted targeting the periscope and UZO pages of every set mark the
locked target (`HudModel::target_mark`, `hud::stations::target_mark`; *reference*): a
triangle whose tip stands on the view's horizontal centre line at the target, pointing up or
down to it, or at the view's edge pointing outwards when the target lies beside the view. Its
colour tells the gyro angle of the TDC's solution, either way (without a solution, that of a
shot straight at the target: *ours*): green under 5°, yellow under 45°, orange under 135°,
red beyond. Manual targeting has no mark, nor have the binoculars.

**Each periscope its own aim.** The attack and observation periscopes are separate
instruments: each keeps its own train (bearing relative to the bow), elevation and power
(`view::Aim`, `View::scope_aims`; the data gives each its own zoom levels). Leaving a
periscope's station keeps where it points; coming back (F3, `O`, the stations bar) shows it
where it was left (`View::set_mode`), whatever view came between. The other first-person
views (bridge, UZO, binoculars) go on from the last aim as before; the guns start at their
rest direction. Both stations work alike, so the TDC, the lock
pick, the card and the notepad take the bearing of the periscope looked through. The drawn
masts turn with their own scope (`documentation/rendering/periscope.md`); saves keep both
aims (`documentation/saves.md`).

**Lock.** `L` (or LOCK) locks the TDC (`TdcCommand::Lock`) on the live ship or submarine
closest to the crosshair within half the optic's field; outside the optics on the nearest.
It picks among the held contacts and the ships the boat has in plain sight
(`periscope::lockable`, `PlayerView::sighted`; `simulation/tdc.md`, Lock): a ship the
optic draws beyond the watch's sighting range locks too (*our choice*). The lock gives the bearing only (the TDC follows it every tick); range,
course and speed stay what they were until the card is sent.
The optics' card (ship, range, AOB, speed) is filled
from the crosshair's contact before any lock, and only its tick (accept) passes the data to
the TDC; without it the TDC keeps its previous (or zero) inputs and the shot misses.

**Card** (`HudModel.card`, the notepad's SHIP/RANGE/ANGLE ON BOW/SPEED rows). Assisted
(the default, `TdcConfig::manual_targeting` off): the crew's estimate of the locked contact,
else of the contact under the crosshair (`tdc_panel::AttackUi::card`; ship = the
recognition entry's display name), drawn as `2942m`, `46Port`, `8Kts`. Its tick (Accept,
`tdc send`) sends `TdcCommand::Estimate(target)`: range, course and speed taken once, then
dead-reckoned by the TDC's auto-update. Manual: the card shows the notepad and the tick
sends the notepad (below); `Estimate` is refused. The page's targeting button (the item
`Expert targeting` in `SolParams`, strings 2044 "Expert targeting" / 2045 "Casual targeting")
shows the mode in force and switches it (`TdcCommand::ManualTargeting`): expert = the patrol's
copy of the realism option `ManualTargetingSystem` on (the player measures), casual = off (the
crew's estimate); the stored setting, the realism percentage and the renown stay as they
were, and each mission load sets the copy back from the setting. In OAE and GWX the estimate's range is rounded by the profile's `[REPORTS]
RangeSteps` (`Tuning::estimate_range`: 50 m to 1 km, 100 m to 2 km, 200 m to 4 km, 500 m to
9 km, 1 km to 12 km, 2 km beyond, to the nearest step); stock keeps it exact. The same steps round the watch officer's nearest-contact report;
no other report (sound man, radar, sonar echo) is rounded. The gyro-angle counter shows the TDC's
solution and so changes when the card is sent. The weapons officer's target orders lock the
enemy they name and, with assisted targeting, send his estimate (`ui/officer-orders.md`,
"The target orders"). No realism setting for the tick was found in the data. With the TDC's
input switch on manual (`simulation/tdc.md`, "Input switch") the TDC page's bearing, range,
AOB and speed dials take the player's values and the TDC holds them.

**Recognition manual** (`N`, "Manual"). One page per ship class of the data: the Sea units
whose folder holds a silhouette `<Folder>_sil.tga` (`UnitEntry::in_recognition_manual`;
stock 49 of 56, OAE 185 of 200, GWX 170 of 186). The units without one are exactly the props
(icebergs, the packs' buoys, barriers, drifting mine and a seaplane), so they get no page. The page list and order are
`opensh_ui::recognition::load_book`'s: merchants (`UnitType` 100–105) first, then the rest,
each by `UnitType` and class id. A page shows the class id, merchant/warship, the silhouette
(side view on a height grid plus 0°/20°/45° views), length, beam, tonnage (mass), top speed,
draught and mast (the cfg's `Mast`; estimated as 0.15 × length + 8 m when missing, marked
"est."), from the class's `ShipParams`. Buttons X, <, >, ID. Identify ("ID", Space) writes
the page's mast height onto the notepad and logs one "Identified as …" line per press.
Display names and nationalities are not shown yet (not available to the game).

**Props are no contacts.** A unit without a page (`ShipParams::contact` false: Sea units
without a silhouette, and the packs' `UnitType` 203 wreck and sea life in the Submarine
folder) is never held by any sensor (sight, hydrophone, sonar, radar): the watch does not
report it, it cannot be locked or identified, and it counts as category `Other` (a kill of
one is no merchant). It stays in the world for collisions and drawing.

**Notepad** (top of the panel): ship and mast, range (m and hm), AOB (S/P), speed, each
with −/+ (100 m, 5°, 0.5 kn; Shift ×10, ×3, ×4) and P/S; buttons:
- **Stadi**: the stadimeter: put the crosshair's horizontal line on the
  target's waterline, the red line follows the mouse (or Up/Down) to the masthead; click or
  Enter takes range = mast / tan(α) (the sine form agrees within 0.1 % below 2.5°).
  Needs an identified mast (wrong identification → wrong range).
- **Clock** / **Stop**: two timed sightings (bearing from the TDC when locked, else the
  view; range from the notepad, so measure it again before stopping; at least 5 s apart)
  give the target's displacement → speed and course → AOB at the current bearing.
- **Send** (the card's tick): assisted, the crew's estimate (above); manual, the view
  bearing (when not locked), then range, AOB and speed to the TDC.
- **X**: clears range, AOB, speed and the clock (keeps the identification) and resets the
  TDC (target speed 0 = point and shoot).

**TDC panel** (right edge, anchored; text scale chosen so it fits beside the optic; on
narrow screens the optic shrinks instead of being covered): lock, bearing, range (hm), AOB, target speed; torpedo speed
at the speed setting, depth, pistol (buttons Spd, Dp−/Dp+, Pistol); single/salvo (S/S; salvo on with no salvo tubes takes the boat's first `[Salvo]`
preset; `AttackAction::SalvoPreset(n)` is the TDC page's salvo knob) and
spread (−/+ 1°, 0–20°); the FaT/LuT pattern dials (straight run with auto, leg with auto,
first turn P/S; LuT second gyro angle ±180° and pattern angle 0–180°; shown only while a
tube holds a FaT or LuT torpedo, `TubeView.guidance`, the LuT row only for LuT); "SALVO IN
PROGRESS (n to go)" while `PlayerView.salvo_pending` > 0; one row per tube: lamp state
(ready, reload seconds, reload stopped, empty), bow/stern, torpedo, gyro angle, run time and
VALID / GYRO LIMIT / OUT OF RANGE. Each tube shows its own solution from the snapshot
(`TubeView.solution`: its mouth, facing and torpedo); without one, tubes firing the same
way with the same torpedo share the TDC's solution (a salvo adds its fan offset, as the
simulation fires it), others read "select to solve". Clicking a row selects the tube
(salvo: adds or removes it). Then the gyro-angle line, UNLOCK/LOCK and FIRE (Enter).

**Typed values.** The TDC page's dials take a typed value after a double-click (range in
metres, speed in knots, angle on bow, bearing, spread and pattern angles in degrees,
torpedo depth and pattern lengths in metres; *our choice*, the stock dials only turn them):
`documentation/ui/hud/dials-and-tdc.md`.

**Headless.** `tdc …` script orders (above) run the same `AttackUi::apply` as the window;
headless screenshots in a first-person view point the optic at the locked target and show
the panel and the open manual. Example (16:9, attack periscope at periscope depth):
`--seconds 70 --view periscope --look 45 --script "t=0:telegraph stop; t=0:periscope;
t=55:tdc lock; t=60:tdc book; t=60:tdc page 0; t=60:tdc identify; t=60:tdc stadimeter;
t=62:tdc send" --screenshot ../tools/local/game/periscope.png`.

**Tests.** Unit tests: optic projection and fov, graduations, stadimeter, mask; notepad →
TDC commands, speed clock maths, per-tube rows and salvo fan, button hits; manual pages;
`tdc` script parsing. `tests/it/attack.rs`: `attack_assisted_lock_tick_and_fire_hits` (lock,
send, fire), `attack_ticked_card_hits_a_7_knot_crossing_ship_at_500_m` and
`attack_unticked_card_misses_a_7_knot_crossing_ship_at_500_m` (lock and fire without the
tick: the TDC aims along the bearing with zero speed and misses), and `attack_manual_stadimeter_clock_send_fire_hits` (manual targeting: lock, identify,
stadimeter, clock twice, send, fire) hit a synthetic crossing merchant;
`real_attack_slice_manual_hits_the_merchant` (`#[ignore]`, `OPENSH_DATA`) does the manual
attack on the slice scenario's merchant with the electric torpedo of tube index 2, whose
track the merchant's lookouts cannot see (stock: identified KLS, stadimeter 2831 m at 60 s,
clock 8.0 kn AOB 53 P, sent at 121 s with a course within 1° of the true intercept, fired at
122 s, a hit).

**Chronometer and launched torpedoes**. A click on the chronometer's face starts the stopwatch, the next stops it, the third
resets it (`PageCommand::Chronometer`; held at 59:59; it no longer starts by itself at a
launch). The packs also bind the speed sheet's "Start chrono" item of the attack and the
observation periscope pages to the stopwatch: profile `[OPTICS] StopwatchItem` lists the
layout's item ids (OAE and GWX `0x260D0004`, `0x2B0D0004`; stock none), and
`Hud::bind_stopwatch_items` makes a click on each work the stopwatch as a click on the face
does; the item shows its second frame while the stopwatch runs
(`HudModel::stopwatch_running`). The launched-torpedo icons (`Torp1`..`Torp6`, up to six)
are clickable
(`PageCommand::SelectTorpedo`): the selected one is tinted and the red needle (dials 40/41,
`DIAL_TORP_ESTIM_*`) counts down its time left, the TDC's run-time estimate at the moment
of firing (`Game::torpedo_estimates`) minus the time since, so a wrong range makes the
timer wrong; a second click deselects, and with none selected the
needle shows the solution's estimate for the next shot.

**Open:** the depth meter (the head height is in `PeriscopeView::head_height`); the AOB tool; display names and nationalities
in the manual; the manual-targeting realism switch in the game's options; reading the optic
values from the camera library at run time.
