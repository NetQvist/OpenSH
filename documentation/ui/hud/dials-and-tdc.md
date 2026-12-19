# HUD: dials and the TDC page

## Dials and the TDC page
Dials (`cfg/Dials.cfg`, bound by `Type`, so the mods' extra dials bind too):
throttle (type 4) values 0..10 over 45°..345° clockwise, one 30° segment per telegraph
step (the four astern steps on the four red segments on the right, emergency astern the
outermost; the same dial definition in all three sets, so the small HUD telegraph and the
station's big one alike), the current needle (`CrtVal`) at the answered step, the second needle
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
tubes in the data's order, "I, III, II, IV"; empty positions hidden). The lamps' `sel` ring marks the selected tube, in salvo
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

Tests: unit `hud::dial_entry` (double-click timing, typed range set and clamped, Escape;
the units' parsing); `tests/it/real_ui_hud.rs` `real_ui_hud_tdc_pattern_dials`
(FaT/LuT button → pattern dials, straight-run click → `AttackCommand`, all sets);
`real_ui_hud_tdc_salvo_switch` (switch press → salvo, the salvo knob replaces the single
knob, knob → preset, press → single; all sets).
