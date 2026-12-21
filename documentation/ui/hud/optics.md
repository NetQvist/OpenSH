# HUD: optics and gun pages

## Optics and gun pages
- `view_area` (after `draw`): the opening of the periscope / UZO / binocular page in
  screen pixels, `circular` for the periscope lens. Stock: between the surround pieces
  (`Black`, `Filter`, `Viewport`); mods: the see-through hole of the page's frame art
  (largest transparent region, found once at bind time) in the page's `Background`, else
  the day surround when it is a picture (OAE binoculars: `Bkgr`), else a `Background`
  inside it (GWX binoculars), else the reticle. The hole is `circular` only when its box is
  about square (OAE's two binocular lenses side by side are not one circle: no circular
  mask cuts them). A hole wider than tall whose top and bottom rows are each one long
  chord about the middle is a round lens cut flat (OAE's and GWX's observation
  periscopes; `HoleShape::FlatCut`). A page without a lens item (no `Viewport`, no surround
  pieces, as GWX's observation periscope, `Page night periscope`) takes its opening from its
  frame picture's alpha this way (`hole_in`: the transparent region's bounding box on a
  4-texel grid, the circle's diameter its width when cut flat); each picture is measured
  once per process (`HOLES`, keyed by the file on disk, its crop and the item's size, at
  most 256 pictures). Render the 3D view there (scissor or a circular mask); everything else
  of the page is opaque art. `ViewArea::field` is the radius of the circle
  the optic's field fills: half the opening's height, half the smaller side of a circle,
  half the width of a flat-cut lens (GWX's "10°" reticle marks fit the width within 6 %,
  the height 28 % off). The game aims the camera at the opening's centre and fits the field
  to that circle (`optic_radius_of`); before, the flat-cut lenses took the height and
  showed the view about 30 % magnified; before that, the mods' binocular pages gave no
  opening and the view was aimed at the screen centre with the default radius (GWX's lens
  sits left of centre, so its baked-in reticle did not mark the look).
  `real_ui_hud_binoculars_show_their_view` (all sets, 2492 × 1319 and 1920 × 1080, day and
  night): the opening is found and the view shows through it;
  `real_ui_weapons_observation_periscope_opening` (all sets, 1920 × 1080; GWX: a flat-cut
  lens, field half its width): the observation periscope's opening, the view through it,
  art round it (stills in `tools/local/ui-hud/<set>-obs-periscope.png`).
- The day surround (`Black`: `redmask.tga` quarters tinted black at alpha 100; the UZO's
  `Filter`: `Binocular.tga` pieces at alpha 140; GWX's `Dark Mask`) of a page that has its
  own frame picture (`Background`: stock `Periscope.tga`, `uzo.tga`; the mods' frames) is
  placed but not drawn (tinted clear): the lens rims are the frame's alone. Drawn, its soft edge darkened the rim a second time
  (0.38 of the view where the frame gives 0.59). The binoculars' `Bkgr` pieces are the
  frame itself and are drawn. `real_ui_hud_optics_keep_their_view_clear` checks the stock
  periscopes' rim against `1 - alpha` of `Periscope.tga` along a row through the lens.
- Engine-drawn parts over the layout (`StationView::engine_overlay`, called from
  `draw_except`): on the stock UZO page (`Background` = `uzo.tga`) the reticle (put under
  the frame's picture so the frame cuts it), the `Compass` strip scrolled to
  `HudModel.optic_look` (relative bearing) in black fading to its ends, and the lock
  triangle (green and pointing up under the crosshair while locked, orange and
  pointing down over it while a torpedo runs). On every optic page
  the card's tick (`Accept`) shows its highlighted orange material while the TDC is locked
  and the cross (`Reject`) otherwise (`UiState::set_lit`: the cross orange before
  the lock, the tick from the lock on and after the shot), and the gyro counter holds the
  last solved angle while the selected tube has none (after a shot: digits, not a
  blank). On every optic page but the stock UZO (attack, observation and night periscope,
  binoculars, the mods' UZO) the page's `Compass` strip scrolled the same way in the
  layout's own colour (`scroll_bearing_strip`; the strips of all three sets span 0–360°
  from the texture's left edge and wrap; the stock attack periscope's strip reads
  "… 340 350 0 10 20 30"). Before these strips were static art
  showing the texture's first window, 0–60°, at every bearing; on the gun pages (`HudModel.gun`, `GunPanel`) the shells' states (0 dark, 1
  aboard, 2 chosen), the loading bar and the counts in the `ShellsNr` font, and the deck
  gun's red aim mark at 1×; in the deck gun's sight (zoomed) its `Range` box gets our range
  scale (0–5000 m, ticks every 500 m) with `GunPanel.range` (the distance to the gun's
  target) as an orange bar and the metres above it, shown and set only there (the
  stock open view at 1× shows only the aim mark; its scale is not in the data). Fitted to the stock views.
- Stopwatch items (`Hud::bind_stopwatch_items`, called once the HUD is loaded with the
  profile's `[OPTICS] StopwatchItem` ids, `game/periscope-and-tdc.md`): each id on an optic
  station's page becomes a `PageCommand::Chronometer` like the chronometer's face, and shows
  frame 1 while `HudModel::stopwatch_running`, else frame 0. The packs bind their speed
  sheet's `Start chrono` on the attack and observation periscope pages; stock binds none.
  `real_ui_weapons_stopwatch_items` checks the ids name that item and a click on it, with
  the speed sheet open, works the stopwatch.
- Periscope lever, height scale and cover (`hud::scope`):
  - The lever (`Periscope move`, the tooltip area, and `Periscope btn`, the handle) is held,
    not clicked: a press on the upper half of the item sends `PeriscopeLever(1)` (raise
    while held), on the lower half `PeriscopeLever(-1)`; letting go anywhere sends
    `PeriscopeLever(0)` (stop where it is), and so does leaving the station while it is
    held. The handle shows its frame for the state (`BmpState` slot 0 level, 1 tipped up,
    2 tipped down; the same order in all three sets). A click raises nothing (before, a click toggled the scope fully up or down).
  - The height scale (`Water level`): the yellow `Sub level` column rises to the keel depth,
    the red `Periscope level` marker stands at `periscope_depth`, both through the
    `Gradation (4,33)(10,228)(20,412)` points (piecewise linear: the scale's numbers 6–20 are
    wider apart below 10). The game gives the marker as the keel depth plus the head's height
    above the water (`eyepiece::scale_mark`), so the scope breaks the surface when the marker
    passes the column; it climbs with the mast (stock 0.5 m/s undamaged,
    the data's `ext_time` ÷ (1 − damage), `simulation/sensors-periscopes-acoustic.md` Periscopes).
  - The cover (`Cover`: `Top cover`, black fading out upwards, over `Bottom cover`, black over
    the view) slides down off the view by `periscope_cover` (its pieces cut to the view and
    their crops with them): the view opens from the top with the soft edge while the scope
    leaves its well and darkens from the bottom up when it goes down. The game opens it
    linearly between 0.3 m and 0.8 m of raised travel (`eyepiece::cover_open`,
    *tuning*) and keeps it shut while the scope is out of action.
  - The cover is drawn first on its page, under the frame art, so it shows only through the
    lens (`UiState::lower`: a subtree drawn right after its parent; `draw::lower_in_order`).
    Stock and OAE list it first anyway; GWX lists it after the torpedo panel with sheets
    1500 px wide that, drawn in list order, blacked out the lens surround and the left of the
    panel. The pieces show between the top piece's top and the lowest piece's bottom (GWX's
    fade overlaps its black sheet and shades the lens top above it). Only a `Cover` group is
    a periscope cover: GWX's UZO `Cover` is a picture on its panel, always shown.
    `real_ui_hud_optics_keep_their_view_clear` (all sets, attack/observation periscope, UZO,
    binoculars at 2492 × 1319): closing the cover changes only pixels where the open view
    shows through (also faintly, under a frame's soft rim), the open view shows through
    round its opening, and the field's radius follows the lens.
  - The stock reticle (pages on `Periscope.tga` with the `DegHL` labels and no `Reticule`
    picture): cross-hair through (362, 340), a ruler at y 122 with ticks down every 14.3 px
    (long 10 px at ±10, short 6 px, −11..11) and one at x 144 with ticks to the right
    (−10..10), 1 px dark ink at 70 %, cut at the lens circle (radius 290), in layout pixels
    fitted to the stock pages and drawn after the cover, so it shows over the glow and
    vanishes over black.
  - The data set's engine-drawn reticle parts (profile `[OPTICS] EngineReticle`,
    `Hud::set_engine_reticle`, set at the HUD's load beside the stopwatch items) gate these
    marks: `centre` the stock periscope's cross-hair and the UZO's centre line,
    `graduations` the rulers and their ticks of both, `lock` the UZO's lock triangle
    (`game/periscope-and-tdc.md`, "Engine-drawn reticle").
- Scene blur: the periscope views blur the 3D scene (not the interface) while the scope
  travels or the boat is above the blur speed (`Renderer::set_scene_blur`, a 17-tap blur in
  the tonemap pass).

Gaps: the compass tape on the optics is not bound beyond visibility. The layout pages draw
no stadimeter line of the engine's (GWX keeps the `stadimeter` part, which the overlay
HUD's optics draw); a later item.
