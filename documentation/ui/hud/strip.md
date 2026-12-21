# HUD: strips, officers and instruments

## Strips, officers and instruments
- Station title (`Title` group of `Page layout`: dark box and text): up for
  `hud::TITLE_SECONDS` (4 s) after each change of station (or of the shown title, e.g. the
  flak seat), then hidden at once (`Hud::tick` ages it; headless stills age it by the run's
  simulated time): the layout's `Title` group gives no hide time in any set
  (`hud::TITLE_HIDE_SECONDS`), so it does not fade.
  Its dark box (`Bkgr`, 200 canvas pixels wide in the layout) is drawn as wide as
  the title's text with the text's inset (3 px) on both sides, at most the text item's
  width (`layout::TitleBox`; e.g. "NAVIGATION MAP" in a box from canvas x 46 to 170,
  the text about 3 px in on both sides; `real_ui_hud_title_box_fits_its_text`). The text
  is 118 canvas px wide in font 13 (glyph advances with no letter
  spacing, the space as wide as the digit `0`: `ui/pipeline.md`), so the box is 124. It shares the top-left corner with the launched-torpedo icons (stock `Torp1` at
  canvas 52,7) and the mods' chart tabs (OAE), which then show alone. Real-data test
  `real_ui_hud_top_strip` (all three sets at 1024×768, 1920×1080, 2576×1022): the title
  and the station page's top-left items keep the centred canvas's x offset (the title
  sticks to the top edge, in the bar above a 16:9 page on a 4:3 screen), the title is gone
  after 4 s, the strip's text cells then do not overlap, and nothing of the station page
  is drawn beside its canvas.
- The bottom strip's backing: each group's `Bkgr` (`Group officers`, `Group messages`,
  `Group feedback`: `bkgr.tga`, a 4 × 4 black swatch at alpha 0x80, `Display=0` without a
  crop) is stretched over its whole item, as are all swatches of 8 × 8 texels or less
  (`draw.rs` `SWATCH_MAX`); with the top strips (`Group msg top bar` `Bkgr`, the feedback
  `Bar`, the officers' `Tip bkgr`) over them the bar is one dark translucent panel with a
  darker top strip and the 1–2 px gaps between the groups as light dividers (x 282, 690),
  on every screen.
- Launched-torpedo icons on the optics pages (`Launched torp`, `Torp1`..`Torp6`): one per
  torpedo running (`HudModel.torpedoes_running`), top first (`Torp1`, at stock canvas
  52,7 where the stock layout shows the icon; the file lists `Torp6` first), each with its
  `BmpState` material (slot 1: the sprite sheet's silvery first row; slot 0 crops a dark
  row). The event camera's own icons stay off while a page with this group shows.
  Each icon is a button (`PageCommand::SelectTorpedo`): the selected one (`HudModel.torpedo_selected`)
  is tinted and the chronometer's red needle times it (`documentation/game/periscope-and-tdc.md`).
- `handle` returns whether the HUD consumed the input (then the camera must not see it).
  Hover shows the `Highlight` frame and tooltips (with no HUD button's tooltip hovered, the
  box most buttons use, the strip above the officers, shows the tooltip of the 3D object
  under the mouse: `set_object_tooltip`, `documentation/game/interiors.md`); the selected officer gets the
  `Selection` frame; officer → category → order rows open. An officer
  off his post (`HudModel.officers_away`, from the crew view's posts not held, all six
  portraits) has his portrait disabled, the button's disabled picture (`OfficerB`, a
  silhouette), and it opens nothing (his orders are refused with his
  post's line, `ui/officer-orders.md`). Every order row opens with all its entries whatever
  the boat has fitted; an order for missing equipment is refused when given.
- Pointer tooltips (`opensh_ui::tooltip`, `Hud::pointer_tooltip`): any control with a
  `ToolTipText` and no `ToolTipBox` of its own, the TDC's buttons and dials among them and also
  a picture that takes no clicks, and any static picture the layout gives a `ToolTipText`
  (`tooltip::has_pointer_tip`; a static picture without one never hides a control's tip), gets a box beside the pointer once the pointer has rested on it
  0.5 s; it fades in over 0.2 s, stays where the pointer was when it began to show, and is gone
  7.5 s after the pointer came (timing and look: `ui/screens/front-end.md`, "Pointer tooltips"). Controls
  with a `ToolTipBox` keep showing their text in that box at once. The box stays down while the
  burial question, the contact dialog or a torpedo drag is up. The weapons page's torpedo
  places have no text of the layout's: their tooltip says what the crew does there and how long
  it still takes (`weapons::slot_text`; `game/weapons-screen.md`). Test
  `real_ui_hud_tdc_buttons_show_pointer_tooltips`.
- Portraits and order rows come from the layout: each portrait button's lit materials
  (1..3) are one cell of the portrait sheet (`OfficerA`, a `Crop` per officer: stock/OAE
  42-px cells CE 0, WP 1, NO 2, sonar 3, radio 4, watch 5; GWX its own 366-px sheet), its
  disabled material (0) the silhouette `OfficerB`. The selected officer's category row
  is his `<officer> orders` group: icon cells of the order sheet (`MainOrders`), the
  hovered one with the orange `Highlight` frame and its `ToolTipText` in the strip above
  (`Tip text`). The sonar man's stock/OAE buttons are `Display=3` with a corner crop,
  drawn as 1:1 cells. Real-data tests
  `real_ui_hud_officer_portraits_and_orders_from_the_data` (a cell per officer, every
  icon unsquashed, all three sets) and `real_ui_hud_officer_bar_shots` (crops in
  `tools/local/portraits/`).
- Tube lamps: the lamp sheet's cells are grey (slot 0), red (1) and green (2): loaded
  green, reloading red, nothing to load grey; the "sel" twin is the selected tube's ring.
- Stealth meter: the level is taken again every 0.5 s of HUD time (`STEALTH_PERIOD`), not every frame; the layout's five tinted entries show one at a time.
- Time compression readout: the factor as a whole number (`X times val green` / `X times val
  red`, the layout's colour pair): the level asked, or the achieved rate when the simulation
  falls more than a tenth short of it (`opensh_hud::game_hud::compression_shown`; never a
  rate it does not reach). The green item while the factor can still go up, the red
  one (orange) at the highest allowed (`HudModel::compression_at_max`, set by
  the window from the highest level offered, `CompressionLimits::top`: the data set's
  `Maximum`, or the top transit level when the transit levels are on). Paused shows 0 in
  green (0 is never the top factor); unpausing returns to 1x, not the earlier factor
  (`SimLink::toggle_pause`). The P button (`Pause`, `MnID` 0x3F010009) is bound to `TogglePause`,
  the Backspace order. `compression_limited` (the achieved rate shown) is carried but picks
  no colour.
- Instrument pairs: telegraph/speed, compass/rudder, fine/coarse depth switch with the
  page's toggle buttons inside the HUD (state kept by `Hud`).

Visibility report (packs): OAE and GWX replace the stealth meter by a visibility report (`Fog_*` levels; GWX
moves it into `Group messages`): one line by `HudModel.visibility`, the weather's
sea-level visibility now (none: no fog), as the mission fog level it is nearest to on a log
scale (`opensh_core::visibility::nearest_fog_level`, the weather's and the sensors' table
`FOG_LEVEL_VISIBILITY_M`: none, light → haze, moderate → medium, heavy → heavy), medium
fog in a wind of 9 m/s or more (`HudModel.wind_speed`, `layout::HIGH_WINDS`, OAE's
weather meter) the `Fog_Medium_High_Winds` level
(`layout::report_level`), never by noise. The packs rename the realism switch
`NoNoiseMeter` "No visibility report" (string 2325, data): it hides the report. By depth
(the officers' report rules, profile `[REPORTS]`): GWX hides it with the keel below 13 m
(`VisibilityHiddenBelow`, `HudModel.visibility_hidden`; string 2355: surfaced or about
periscope depth), OAE's meter reads "no fog" below 20 m (`VisibilityClearBelow`).
Hovering the shown level gives the layout's title from the data as a pointer tooltip: OAE's
`Fog_*` pictures carry `ToolTipText` 4996 (the heavy level 4999), so OAE's meter shows its
visibility title; stock and GWX have no static picture with a `ToolTipText`.

Gaps: tube lamp slot meanings are Likely. Instrument pairs alternate only when their groups share a place (GWX shows the rudder dial
beside the compass; its strip defaults to the fine 25 m depth gauge while the 200 m
one is also in the data: which the stock set picks is Unknown). GWX: its gauges are not in the chief engineer's menu (a separate
HUD button, not bound); its big compass overlays inside the strip group are hidden.
