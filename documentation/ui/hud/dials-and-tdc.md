# HUD: dials and the TDC page

## Dials and the TDC page
Each `cfg/Dials.cfg` record is bound by its `Type` alone, never by its name
(`hud::dials::DialKind::of`), and its value laid over its face by `DialVal`/`RealVal`:

| Type | Kind | Value (model field) |
|------|------|---------------------|
| 0 | `Depth` | keel depth, the ordered depth on the second needle |
| 1 | `Speed` | speed in m/s (face in knots), the ordered speed |
| 2, 3 | `ShaftRpmPort`, `ShaftRpmStarboard` | shaft revolutions per minute, signed, negative astern (`shaft_rpm`; GWX; one plant per unit, so both show it, noted in the log when the dials bind) |
| 4 | `Throttle` | answered telegraph step, the order on the second needle |
| 5 | `Rudder` | rudder, port positive, the ordered rudder |
| 8 | `ClockHour` | HUD clock hours + minutes / 60 (`clock`; OAE, GWX) |
| 9 | `ClockMinute` | HUD clock minutes + seconds / 60; the seconds hand is a type-9 record whose `DialVal=0,21600` turns it once a minute (OAE, GWX) |
| 12 | `Compass` | heading (the card), the ordered course |
| 13, 14 | `ChronoSec`, `ChronoMin` | the chronometer; the minute hand turns once in 12 minutes (the small face's figures 0, 3, 6, 9), as the run time's (type 41) |
| 15–19 | salvo switch, torpedo depth, speed scale, speed setting, pistol | the TDC |
| 20–23 | straight run, second gyro, leg, pattern angle | the FaT/LuT pattern |
| 24–33 | bearing (and units), range, AOB, target speed, gyro (and units), tube, salvo preset, spread | the TDC |
| 34, 35, 36 | `Fuel`, `Air`, `Battery` | the supplies |
| 37, 38 | `BatteryFore`, `BatteryAft` | the fore and aft battery's charge (`battery_banks`; GWX; the simulation keeps one battery, so both show it, noted in the log when the dials bind) |
| 39 | `Co2` | the air dial |
| 40, 41 | `RunSec`, `RunMin` | the estimated torpedo run |
| 42 | `NotepadAob` | the notepad's AOB |
| 48–53 | `TubeDoor(n)`, n = type − 48 | tube n's outer door, 0 shut ..= 1 open (`tube_doors`, tube order; GWX); a tube the boat lacks hides its indicator |
| 56 | `InputSwitch` | the TDC's input switch |

Every type the three sets use is driven except type 43 (`DialKind::DROPPED`): OAE's
`TDC_autoupdate` knob, marked unused in its own file, whose work its type-56 switch does.
Any other type is `DialKind::Other` and has no needle value.

Dials (`cfg/Dials.cfg`, bound by `Type`, so the mods' extra dials bind too):
throttle (type 4) values 0..10 over 45°..345° clockwise, one 30° segment per telegraph
step (the four astern steps on the four red segments on the right, emergency astern the
outermost; the same dial definition in all three sets, so the small HUD telegraph and the
station's big one alike; a press in the gap past the ends of a circular dial counts for the
nearer end: just past flank ahead is flank), the current needle (`CrtVal`) at the answered step, the second needle
(`NewVal`) at the order; speed (1) in m/s (face in knots); rudder (5) positive = port, the
second needle at the ordered rudder;
compass (12) the card turns by −heading, the ordered-course pointer by ordered − heading;
depth (0) fine 0..25 m and coarse 0..260 m. `CmdOnDrag` dials order while dragging;
the others (the boat's throttle, speed, rudder, heading and depth dials: a command, no
`CmdOnDrag`) order at the press and again on release if a drag moved the value
(`DialDef::acts_on_press`); clicks set the ordered value at the pointer. `Logarithmic=f`
dials (the TDC range, 300–10 000 m, f = 30) bend the share `t` of the way through the value
range to `ln(t·f + 1) / ln(f + 1)` before it is laid over the sweep, so 1000 m (7.2 % of the
range) sits 0.3357 of the way round; a factor of zero or less leaves a dial linear; the
inverse for a click is `((f + 1)^u − 1) / f` (`hud::dials::to_face` / `from_face`, test with
the 1000 m face). TDC page:
a tube whose torpedo runs a pattern (`AttackModel.pattern_tubes`) shows its `Fat/Lut <n>`
button above the lamp (`Fat and Lut` group); pressing it selects the tube and swaps
`Torp settings` for `FaT/LuT settings` (straight run 0–12 500 m, second gyro angle,
leg 0–1600 m, pattern angle: the data's dial ranges), pressing again swaps back. The
two-position switches, salvo (type 15), pistol (19) and the packs' TDC input switch (56,
`Toggle_TDC_autoupdate`; type-56 dials with another command are its needle's holders and
not bound), flip on a press anywhere on them (`TdcSetting::Salvo` / `Magnetic` /
`AutoUpdate` → `TdcCommand::ManualInput`), not by the pointer angle; stock's input switch is
the `Autoupdate` check box. The TDC page's target-data dials (bearing, range, AOB, target
speed) turn and take typed values only with the input switch on manual; on auto they show
the TDC's tracked data (`HudDials::manual_input`; our reading, `simulation/tdc.md`). Salvo mode shows the
`Tubes salvo sel` knob instead of `Tubes single sel` (so the knob's caption, from the layout's
labels, switches from string 2771 TUBE SELECTION to 2772 TUBES SELECTION) (the one beside it: GWX has a second
`Tubes single sel` in its FaT/LuT settings); the salvo knob (type 32, positions 1..8) picks
the boat's `[Salvo]` preset (`TdcSetting::SalvoPreset(n)` → `AttackAction::SalvoPreset`:
`SalvoTubes(mask)` + `Salvo(true)`) and shows `TdcModel.salvo_preset`; the single knob
(31) selects a tube. Each knob group has its own label (strings 2771 / 2772, "TUBE
SELECTION" / "TUBES SELECTION") and face marks `Sel 1`..`Sel 8`: the single knob shows
only the boat's tubes, the salvo knob's marks get `TdcModel.salvo_labels` (the preset's
tubes in the data's order, "I, III, II, IV"; empty positions hidden). OAE's optics pages have
one knob for both modes (a type 32 dial, no `Tubes single sel` beside it): on single shots it
shows the `Single` picture the data has beside the knob's `Salvo` face, stands at the selected
tube and selects one; on salvo it is the preset knob (`hud::dials::single_face`, `kind_now`;
the swap is our reading of the unused picture). GWX's optics knob works alike; its salvo face
is painted into the panel, so on single shots it takes the attack map's single-knob face, the
blank ring with the numerals of the boat's tubes (`attack_map_face`, `Hud::dial_face_marks`,
*ours*). The lamps' `sel` ring marks the selected tube, in salvo
mode the salvo's tubes (`TdcModel.salvo_tubes`): the tubes `Q` opens and Fire launches.

Gun pages: a click on a shell sheet (`AP_shell` ..) sends `PageCommand::GunShell`
(`GunCommand::Ammo`); a press or drag in the deck gun page's `Range` box sets the laid range
(`PageCommand::GunRange`, 0 at the bottom to 5 000 m at the top, 50 m steps;
`GunCommand::Range`: the round falls where it is laid, whatever the target's range; the
page's orange bar and number show `StationView::range`). TDC dials also take the mouse
wheel over them (1 degree, 0.5 kn/m, 3 % of the range per line). A double-click on a TDC
dial (bearing, range, angle on bow, target speed, torpedo depth, spread, the pattern
dials) opens a typed entry over it (`hud::dial_entry`, *our choice*: the layouts have no edit box on the attack pages): a box with the layout's edit
box backing (`Back_1.tga`) and font, holding the dial's value; typing replaces it,
Backspace, Enter sets the dial (clamped to its range, a bearing wrapped; `30S`/`30P` or a
sign for the angle on bow), Escape or a press elsewhere cancels. Units are the dial's:
degrees, metres, knots. While it is open the window gives the keys to the HUD
(`hud_pointer`), not the key table.

Tests: unit `hud::dials` (the clock hands at 13:30:15: hours 13.504, minutes 30.25, the
seconds hand a quarter turn on; the shaft, battery and tube-door values, tube 3 open, absent
tubes hidden; every used type driven but 43); unit `hud::dial_entry` (double-click timing,
typed range set and clamped, Escape; the units' parsing);
`tests/it/real_ui_hud.rs` `real_ui_hud_every_dial_type_is_driven` (every type in each
set's dial file maps to a driven kind, 43 dropped; unbound records printed);
`opensh/tests/it/real_hud.rs` `real_hud_oae_clock_hands_turn` (OAE's three clock hands
stand at the HUD clock and turn as the game runs); `tests/it/real_ui_hud.rs` `real_ui_hud_tdc_pattern_dials`
(FaT/LuT button → pattern dials, straight-run click → `AttackCommand`, all sets);
`real_ui_hud_tdc_salvo_switch` (switch press → salvo, the salvo knob replaces the single
knob, knob → preset, press → single; all sets);
`real_ui_hud_optics_tube_knob_follows_the_mode` (the packs' optics knobs: face, needle and
click in both modes).

## The HUD clock
The game keeps one clock, the mission clock (`MissionInfo::time_at`): the log's times, the
chronometer and every rule run on it. The HUD clock alone (the strip's hour and minute
readouts and the packs' clock hands, dial types 8 and 9) shows the local time at the boat:
`opensh_hud::game_hud::hud_clock` moves the time of day by one hour per 15° of the boat's
longitude east (*reference*; 1 800 000 map metres at 120 000 m per degree), wrapped to the
day. The offset is whole hours, the longitude's nautical time zone rounded to the nearest
hour (*ours*; `opensh_sim::mission::clock_zone_hours`, the zone a mission file's start time
is read in), and it counts from UTC, so a mission file's clock, already on its origin's
zone, is not moved twice: at the mission's origin the HUD shows the briefed time, 30° further
east two hours more. Minutes and seconds stay the mission clock's. Without a player boat
the mission origin's longitude counts. Tests: `game_hud::model::clock_tests` (30° E is two
hours ahead, the wrap at midnight and across the date line, a zone clock not moved twice).
