# Rendering: effects, wakes

Part of [effects](README.md) (input types, determinism).

**Wakes** (ocean pass; drawn only with a sea; at most 32 wakes, 1024 trail points (64 a wake), nearest
first; positions relative to the camera, exact far from the origin). The look follows the
original's wakes at 5, 11 and 15 kn and its warships' (observed in the original stock game, `notes/observed/presentation/wake.md`) and the
data's wake strips (`notes/formats/val/ship-wake.md`, `ShipWake`); the numbers are ours where the data
has none:
- *Kelvin waves*: analytic stationary-phase pattern behind the bow — the transverse and
  divergent systems with wave angle `tan θ = (1 ∓ √(1 − 8 tan²α)) / (4 tan α)` inside the
  19.47° wedge and phase `k₀ r cos(θ − α) / cos²θ`, `k₀ = g/U²` (Lamb, *Hydrodynamics*
  §256; Lighthill, *Waves in Fluids*, 1978). Added as a slope (normal perturbation) to the
  wave grids' slopes; amplitude `0.04 U²/g · √(beam/8)` (low: no wave pattern shows beside
  the wakes observed in play in a moderate sea) decaying as `√(L/(L+r))` inside the wedge
  and as `(L/(L+r))^(1/3)` along the bright arms (within 0.05 of their `tan α`,
  `KELVIN_CUSP_WIDTH`: the cusp line's slower fall-off, Havelock; there the two systems
  meet with the divergent waves 2/3 of the transverse wavelength, which the
  stationary-phase roots give), range 15 L (≤ 800 m), an Airy-like fade outside the cusp
  line, waves shorter than the pixel's long footprint axis faded out (no moiré at grazing
  views). Above the length Froude number 0.49 the bright arms move in to Rabaud and
  Moisy's angle `tan α = √(2πFr² − 1) / (4πFr² − 1)` (`wake::kelvin_arm`, per wake in
  `WakeUniforms::kelvin`: a 100 m escort at 35 kn 18.2°), the waves outside them, out to
  the wedge, at 0.35 (`KELVIN_OUTSIDE_ARM`). In a turn the pattern is laid onto the path
  (`kelvin_frame`): evaluated along the circle through the bow of the trail's curvature
  at the stern (`wake::kelvin_bend`, straight below 1/20 km), so the divergent waves crowd
  on the inside and stretch on the outside and nothing shows ahead of the bow
  (`gpu_a_turning_hulls_kelvin_waves_bend_with_it_and_stay_behind_the_bow`;
  `wake-physics.md`, sections 1 and "What this means for OpenSH", 6).
- *Hull frame on the displaced sea*: the bow wave, the side wash and the trail's gate are
  laid out on the displaced surface point (`in.rel.xz`), the trail itself on the
  undisplaced one (its foam moves with the water). Laid on the undisplaced grid, the band
  slid by the waves' horizontal displacement, opening strips of open water between hull and
  foam and pushing foam ahead of the stem (`gpu_hull_wash_hugs_the_hull_in_a_choppy_sea`).
- *Patch edges fade*: the bow wave and side wash fade in over the stem (`−0.01 L … max(0.02 L, 0.8 m)`, and the side wash's
  0.3 m base margin grows in with the entry, so a short hull, the periscope's feather, starts
  as a V at its stem rather than a square-fronted strip) and
  out past the stern (`1.0 L … 1.3 L`), the trail is gated to zero ahead of the bow
  (`gate` in `sample_wakes`), and the lacy part of whitecaps and wake foam is multiplied by
  a smoothstep of its own strength (wake foam also gets fainter, not only lacier, as it
  thins), so no straight patch edge and no stray white cracks where the foam strength is
  about zero (`gpu_wake_leaves_the_sea_ahead_of_the_stem_untouched`).
- *The wake strips from the data* (`Wake::hull_strip`, `HullStrip`; the game reads every
  `ShipWake` of a ship or boat class from its model's `.val` and the `.val` of the parts its
  `.eqp` mounts from `data/Objects`, a boat's conning tower, `opensh_fxdata::wake_strip::read_unit`,
  `opensh_present::effects::HullStrips`: the classes with units at the start while loading, any
  other class once, when its first unit is seen, `EffectsTracker::stream_hull_strips`;
  `None`: the size rules below). The data's widths and speeds are in units of 10 m and
  10 m/s (`opensh_core::units::WAKE_DATA_UNIT`; our reading, `notes/formats/val/ship-wake.md`,
  "Units"); `HullStrip` holds metres and m/s. Each strip has a role by its height band
  (`Height`, the depth of its node below the sea; `effects::ClassStrips`):
  - the *hull's* (laid with its waterline node at the sea): the surfaced trail. Its strip
    time (`TotalWakeTime`: stock merchants 120 s, destroyers 60 s, the boats 30 s), start
    half width (`StartParameters`: 9 m for the Type VIIC, 17–21 m for destroyers, 25–28 m
    for merchants, 42 m for battleships) and opacity speeds (`GlobalTransparency`);
  - the tower's *awash* strip (a boat's, laid only 1.9–5.6 m down: the hull under, the
    tower cutting the water; stock Type VIIC 10 s, ±6 m): the wake of the tower alone;
  - a *mast's* (on a periscope or snorkel node, laid 1–5 m down: a raised mast at depth;
    5 s, ±1 m): each feather's.

  With strips in the data a boat whose hull and tower are under lays no foam trail (the
  bands end above periscope depth); the fade times of the hull's strip
  (`1 / FadeInSpeed`, `1 / FadeOutSpeed`) set how fast the boat's exposure wake grows and
  goes (`documentation/game/rendering.md`). The viewer (`--wake`) passes the model's first
  strip.
- *Foam opacity vs speed* (`wake::hull_opacity`): with the data, linear between the
  strip's `MinOpacitySpeed` and `FullOpacitySpeed` (10 m/s units: the Type VIIC full from
  5 m/s, 9.7 kn, where the observed wakes at 5, 11 and 15 kn put it; a merchant from
  2.7 m/s, a destroyer from 6 m/s), up to a quarter more at twice the full speed; else
  `wake::foam_opacity`: linear from rest to full at 4.6 m/s (9 kn), up to 1.25 at 7.6 m/s
  (fitted to the 5/11/15 kn wakes observed in play: faint and short, white, brighter).
- *The strip's width per ship* (`wake::strip_half_width`, `WakeUniforms::skirt`): half
  width from the centre line, `s₀·(0.35 + 0.65 r²)·(0.4 + 0.6 smoothstep(1, 8 m/s, U))`, at
  least `0.5 beam + 0.3 m`, with `s₀` the strip's start half width in metres (the data's
  `StartParameters`, 10 m units; without data `1.82 beam^0.877`, the power law through the
  Type VIIC and the battleships) and `r` the opacity (at most 1). The data's start width is
  the observed width: the Type VIIC's 0.9 (9 m in both stock and GWX) is 1.45 of its 6.2 m
  beam, and in the original the boat at speed lays one band about three beams across, about
  a beam of white each side of the hull (`notes/observed/presentation/wake.md`, "External
  views at flank and a slow convoy"). 9 m for the boat from about 15 kn, 16 m (0.8 beam) for
  a merchant at 8 kn, 21 m for the stock destroyer at 25 kn; the boat at 5 kn little more
  than its own breadth (the speed terms *our fit*: slow ships faint, narrow and short).
- *Hull foam* (`sample_wakes`): one band with the trail, following the hull's plan. In the
  hull's frame (`x` behind the wake's bow, the hull's foremost point; `y` across; `hb(x)`
  the waterline half breadth: a fine entry over 0.15 L, narrower at the stern) its half
  width is `mix(hb + 0.3 m + 0.15 beam, H, smoothstep(0.3 L, 1.0 L, x))`
  (`WAKE_STRIP_FORE_MARGIN`, `WAKE_STRIP_WIDEN`; `H` the strip's width above): a pointed
  entry like the hull's, hardly wider than the hull over the fore body, widening along the
  after body to the trail's width at the stern, then straight, parallel edges on into the
  trail. Its density is the trail's: even across, `1 − smoothstep(0.45, 1, r)` of `r =
  |y|·ragged / half width` (`WAKE_STRIP_EDGE`, the edge ragged by the streaks, the foam
  texture and the large patches as the trail's), thicker and thinner along the streaks
  (`(0.85 + 0.3 streak)(0.9 + 0.2 n_L)`), 0.65 as dense alongside as behind the stern
  (`WAKE_STRIP_ALONGSIDE`, full from 1.1 L), its strength the trail's at the stern
  (`opacity × (0.7 + 0.3 smoothstep(1, 8 m/s, U))`, `wake::bow_strength` = `trail_intensity`
  at age 0), drawn at 0.85. From 3 to 5.7 m/s, a churned wash builds round the hull,
  opening out from the stem like the bow wave that lays it to about a beam of white each
  side by mid-length, and never the same along the hull: its reach from the waterline is
  `beam · (0.26 + 0.68 open + 0.27 shoulder)(0.55 + 0.9 surge)(0.75 + 0.5 streak)` (full to a
  fifth of the reach, then fading out; the distance bent ±15 % each by the foam pattern and
  the patches), going over to the trail's width between 0.85 and 1.15 L; its density
  `0.32 + 0.63 streams + 0.22 surge`, with streams picked by the streaks and large patches.
  At speed the underlying band thins to 55% and a broken crest follows the hull map's
  diverging wave from 0.05 L aft of the stem. The hull also shades the foam beside it.
  `open` is `smoothstep(0, 0.45 L, x)`. `surge` is noise in the flow frame (cells
  13 m along, 6 m across, so the two sides differ), which stays with the water: the surges
  run aft along the hull at the boat's speed. `shoulder` widens it at the bow shoulders
  (0.02–0.1 L in, out by 0.2–0.5 L). In a turn `bow_sweep` estimates sideways
  speed relative to headway from the track a quarter length back. For a circular
  track the ratio is half the length times curvature, limited here to ±0.4. The
  second flow component carries this signed ratio. It widens and thickens the wash
  on the advancing side, reversing from bow to stern. The wash stays continuous
  through hard turns (*our fit* to observed views of
  the original from straight above, from ahead and close at the bow,
  `notes/observed/presentation/wake.md`). A little white at the stem's waterline
  (`e^(−x/0.04 L)`; the bright splash there is the bow's spray particles). Nothing ahead of
  the stem: it fades in over `0 … max(0.03 L, 0.8 m)` behind the wake's bow (the stem
  meets the water a little aft of the hull's foremost point), and out over `1.0 … 1.3 L`
  under the trail of the same width. At the stern the trail shares the hull's
  displaced surface coordinates so a passing swell cannot pull the two apart.
  The foam gradually moves with the water as it spreads astern.
  The Kelvin waves (slopes only) stay; they draw no foam.

  The variation is noise in the flow's frame at three scales: large patches
  (value noise, cells about 26 m along × 7 m across), streaks along the flow (7 m × 1.6 m
  and 2.5 m × 0.6 m, `wake_flow_streaks`) and the data's foam texture. The noise repeats
  every 910 m along and 168 m across (`wake::FLOW_PERIOD`, whole cells of every octave).
  The flow's frame is the hull's (along the heading and across from the bow) moved along
  by the way the hull has run (`Wake::run`, metres run ahead through the water, counted
  per unit by the game's effects tracker and reduced every 72 periods,
  `wake::run_coordinate`): the foam stays with the water as the hull runs on, turns with
  the hull in a turn, and does not move when the speed changes, the camera moves or the
  render origin changes (`foam_keeps_its_coordinate_along_the_track`,
  `gpu_sea_and_wake_do_not_move_with_the_render_origin`). (Laid on the bow's world
  position along its heading, the pattern raced across the hull as soon as the heading
  changed, by the boat's distance from the world's origin times the turn.) The trail
  reads the same coordinate, the stern's less the distance along the curve
  (`wake-foam-trail.md`), so the band and the trail are one pattern. It only thickens and thins the
  foam, it never cuts holes: drawn as soft foam (below), the band is an even, finely
  speckled lace, brightest near the moving hull (a band cut into crisp patches read as torn
  white paper beside the hull; a narrow rim at the waterline with lace opening outward in a
  V and a narrower trail from the stern did not look like the original's one band). The
  white on the water the hull map heaps along the fore body is drawn as soft foam too, at
  the band's 0.65 alongside (`hulls-in-water.md`). The bow wave stays low (no tall sheet).

The foam, the trail and the calm water beside the hull: `wake-foam-trail.md`; the mast feathers, the hull wash and the cost: `wake-wash-and-cost.md`.
