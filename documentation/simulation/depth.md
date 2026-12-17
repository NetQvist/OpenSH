# Physics: depth (submarines)

**Depth (submarines; `physics/vertical.rs`, `documentation/simulation/physics-review-submarine.md`
items 1, 2, 7, 8).** Keel depth (the depth gauge) = reference-point depth + `depths.surface`;
the reference point is at sea level when surfaced. Ordered depth is clamped to [`surface`,
`max`] *(data)*; an order at or above `surface` surfaces the boat. Forces are masses (+ = up):

*Depth datum* (`physics::Depths::{datum, keel_depth, reference_depth, surfaces}`, the one
conversion; physics, the gauge (`PlayerView::keel_depth`), orders, the periscope limit, the
seabed, collisions, damage and the radio rule use it). **The gauge reads the keel** (option B of three: A `SurfaceDepth` below the waterline, B the surfaced
draught, C a fitted offset). The reference point is the model origin, the waterline of the
surfaced boat (`notes/formats/dat/README.md`: y = 0); the gauge's zero lies `Depths::keel` below
it: the lowest point of the model's hull (its longest part), else the data's draught (cfg
`Draft`, `.sim` `Surfaced.draught`) when the model is missing or implausible (keel outside
2-15 % of the length; `data::model_keel`). Stock: VIIC 4.53 m (cfg 4.8), VIIB 4.53, IIA
3.81, IID 3.78, IX 4.95, IXD2 5.27, XXI 5.67; the packs' VIIC 4.58; their IXB/IXC models
carry an emblem 18 m down, the hull still gives 4.96. `SurfaceDepth` stays the shallowest
order (an order at or above it surfaces the boat).
Why B: observed figures (stock Type VIIC,
`notes/observed/handling/periscope-exposure.md`): surfaced she draws about 4½ m; at 12 m on the gauge
the surfaced waterline mark is about 7½ m under; the tower top, about 6 m above the
waterline, is about 1½ m under at periscope depth and breaks the surface at about 10½ m;
the attack head housed is about level with the bridge, 5 m above the waterline mark,
fully raised 2½-3 m clear of calm water. The model gives 5.72 m for the tower top (10.25 m
on the gauge at the surface, 1.75 m under at 12 m) and 5.26 m for the housed head (2.79 m
out raised; observation scope 2.78 m). the observed calm-sea readings agree: surfaced at a
standstill and at flank the VIIC reads 5 (4.53), a IXC 5 (4.95) and a IIA 4 (3.81; its
`SurfaceDepth` 5.0 would read 5). The earlier "surfaced reads 6 m" (*observed by an
in the original stock game*, `notes/observed/handling/orders.md`, `notes/observed/handling/diving.md`) is a boat
30-60 s after surfacing from periscope depth, in the seaway of that mission (4-7 m): 6 on
the gauge is 5.5-6.5 m, within the rounding of a boat back at her waterline (under 0.5 m
low from about 40 s, `notes/observed/handling/surfacing.md`); not squat or a bow wave (the
calm flank run reads 5), not gauge lag. Ours is back within 0.5 m of her trim by 40 s
after an ordinary surfacing ("Ballast"). The refit under B (only our tunings): the HP
blow now waits with the planes for the order's dead time (observed: every depth order
starts with a delay; stopped at periscope depth the gauge does not move for about 10 s),
the flood-time law's slope 2.5 → 2.3 s per museum second (replaced by the ballast law the same day, "Per-boat handling"); the
observed crash dive is replayed after its surfacing (as observed), and observed runs
hold (`notes/observed/handling/handling-response.md`; tests `real_handling_response_*`,
`observed_*` in `tests/it/physics.rs`). The packs' `SurfaceDepth` 8-10 m no longer lifts
their boats. *Open:* "a third raised leaves about 1 m out" does not follow from
the drawn head and the data's linear 5 m travel (stock VIIC −0.5 m at a third, 1 m out at
64 %); a swell of 1-2 m dipping the 2.8 m head "often" needs the boat's heave and pitch as
well as the crest.
- *Buoyancy*: reserve `R = m_sub − m_surf` *(data; VIIC 104 t)*, else 13.5 % of the surfaced
  mass *(historical)*. Net force `R·(1 − flood) − R·above(d) − trim` with `above(d) =
  (1.3 m − d)/1.3 m`, ≥ 0 (1.3 m to the deck, *historical*; above the trim the hull out of
  the water pushes down). Flooding the main tanks lets the boat settle; once under, a
  trimmed boat with flooded tanks is neutral.
- *Planes set the path* (`vertical::{helmsman_rate, path_limits, hull_pitch, wanted_pitch,
  pitch_step}`): the depth helmsman wants `w* = −error/16 s`, no more than the steepest
  path gives (`u·sin γ_max`: out-of-trim drift such as the negative tank comes off the
  angle) and no faster than he can still check before the depth: `|w*| ≤ √(2·a·(|error| −
  w_closing·4 s))` with the braking `a = 0.35·u·γ̇_max` *(tuning: no overshoot)*. He orders
  the path angle `γ* = asin(clamp((w* − w_b)/u, −sin γ_max, sin γ_max))`, γ_max = 19.5° down,
  in a crash dive too (`PATH_CAP`), 20.5° up (`RISE_PATH_CAP`: the recorded rises at 1.22-1.25 m/s), never more than the planes hold, `13°·(u/4 kt)²` ×
  plane health × diving crew (≤ 1). *Observed in the original stock game* (`notes/observed/handling/diving.md`): a
  VIIC at the submerged flank dives, crash-dives and rises at 1.2 m/s (7 kt shown while
  diving), a path about 19-20° steep, while the hull in the side view is pitched only 11-13°. The **hull's
  pitch** follows the path up to its own caps (`hull_pitch`): 12° down (*historical*
  12-15°, the observed crash dive 11-12°), 12° in a crash dive and 12.5° up (*observed in the original stock game*: 11-12° down crash-diving, 11-13° up rising; were 15° and 8°, from history and
  playtest of OpenSH). 13° at 4 kt is *tuned* to history's 0.46 m/s (a boat diving at 4 kt
  through the water, the planes' drag taken: 0.53 m/s with the dive tank's descent weight,
  12°; test `submerged_depth_rate_from_the_planes`). While the deck is not yet under
  the waterplane holds her nearly level: the angle grows from 2° to 10° as the tanks flood
  *(historical: "2° rising to 10° as the bridge screen dips")*; the hull keeps that limit
  down to 0.5 m below the awash depth while the main tanks are not yet full
  (`vertical::afloat`, `AFLOAT_MARGIN`, *tuning*), so a boat hanging at the awash depth on
  her last reserve does not take the planes' full angle each time she dips under (stock
  VIIC from 17 kt: 8.0° afloat; test `normal_dive_angles`). The path follows `γ*` with
  a 3 s lag but at most 2°/s × plane authority (at least a quarter of it) *(observed in the original stock game, `notes/observed/handling/diving.md`: a
  1.2 m/s descent turns to a 1.2 m/s rise in about 20 s once the planes answer; was a
  1.5°/s guess)*; the hull no faster. `w = u·sin γ + w_b`, lagged 4 s. While the deck is
  not yet under, the planes only add their lift `c_L·u²·m·sin γ/sin 10°` to the buoyancy.
  After a depth order given submerged the planes stay where they are for 7.2 s
  (`orders::PLANES_DELAY`, "Order execution"; 5 s for an order to surface,
  `SURFACE_PLANES_DELAY`, whose HP blow waits 7.2 s, `BLOW_DELAY`; a newer depth order
  meanwhile keeps them at least 4 s more, `PLANES_REORDER_DELAY`, was 4.4 s); under water
  the vents answer the order at once; on the surface the vents and the planes act at once,
  with the tower still out after half the delay ("The dive sequence"). Then the
  helmsman steers for the new one: a boat diving at 1.2 m/s goes on down about 20 s and 18 m
  after "maintain depth" and settles about 45 s after it *(tuning to observed runs on the
  stock game at 1×, default realism, Type VIIC: 17 m from 42 m, 15 m from 23 m,
  about 20 s, settled about a minute later)*.
- *The dive sequence* (`physics::dive`; observed account,
  `notes/observed/handling/dive-sequence.md`). A make-depth order (P or a dial click; the crash dive
  stays its own order) runs as a sequence of plane, tank and engine states, all in
  `Row` and saved:
  - *Planes* (`PhysicsState::planes(id)` = [bow, stern] in rad, + rise; Snapshot
    `UnitView::planes`): the planesmen command `30° × w*/w_max` (`MAX_PLANE_ANGLE`) and the
    planes slew there at 3°/s (`STERN_PLANE_RATE`, *observed*: about 10 s to the 30° stop;
    the bow planes at 6°/s, `BOW_PLANE_RATE`, *tuning* so that the observed maintain-depth
    runs and the observed dive from periscope depth hold with one dead time) × plane
    authority (at least a quarter). The
    path angle follows what the planes are set to (`deflection`, the planes weighted by
    their flow, `handling.plane_flows`), lagged 1.5 s (`PATH_TAU`, *tuning*), up to the
    same γ_max; descent and rise at most 1.28 m/s (`vertical::MAX_DEPTH_RATE`, *observed*
    1.2-1.24 m/s, `notes/observed/handling/diving.md`; 1.28 *tuning* to the observed rise from 145 m).
  - *Bow planes* (`PhysicsState::bow_planes_out(id)` 0 folded … 1 rigged out; Snapshot
    `UnitView::bow_planes_out`): folded while surfaced; they rig out over 8 s
    (`BOW_UNFOLD_TIME`, *observed*) when a dive is ordered or the boat is submerged, and
    act only once fully out; they fold again on the surface once level (within 1°,
    `BOW_FOLD_ANGLE`, *guess*).
  - *Dive tank* (the negative tank; `PhysicsState::dive_tank(id)` 0..1, half at trim,
    `DIVE_TANK_TRIM`): floods full at a make-depth order from the surface to push her down,
    and is pumped back to half as she nears the depth (aims at the error ahead of
    `w·12 s`, `DIVE_TANK_LEAD`, across 3 m, `DIVE_TANK_BAND`, *tuning*; going down it only
    fills, coming up it empties only once she has stopped sinking). It floods full only in
    a dive ordered on the surface, and only to max(`PeriscopeDepth`, tower) + 3 m when the
    order is that shallow; a dive ordered deeper floods it full only until the deck is
    under. Otherwise, descending under water (below that depth, and in any order given
    submerged) with more than `model::DEPTH_REACHED` (1 m) to go it holds a small extra
    weight, trimmed back by the same lead as she levels off (`dive::descent_fill`): from
    the trim with planes whose flow reaches the full path (`PATH_CAP`) to
    `DIVE_TANK_DESCENT` 0.531 with no flow, by the share of the steepest path the planes
    fall short (by their flow alone: damaged planes are not made up for), times the
    control-room crew (none: no weight) (about 0.16 t on a stock VIIC at ahead slow,
    0.21 t stopped; nothing at standard and above, where the helmsman would only take it
    off the planes' angle again). *Observed account* (
    `notes/observed/handling/dive-sequence.md`, "Tanks and planes in a dive": the path runs
    steeper than the hull partly by the diving tank's small extra weight, flooded while
    descending and trimmed back when levelling; slow she goes down mostly on it), *fit* to
    the recorded slow dive (`notes/observed/handling/sea-floor.md`: ahead slow, D 3 s after
    the telegraph, 6 / 16 / 32 m at 30 / 78 / 156 s; model 5.7 / 15.9 / 32.0 m at 2.5 kn,
    0.21 m/s; the planes alone gave 0.10 m/s; test `real_handling_response_sea_floor`).
    Stopped she sinks about 0.1 m/s on it. Coming up it only empties: P from depth comes up
    on the planes and this tank, no main-ballast blow. A crash dive floods it full until
    periscope depth; surfacing leaves it at half.
  - *Main ballast*: the tanks fill at `flood_share(d) = 1 − (2/3)·e^(−d/26 m)` of the full
    rate (d the reference depth below the surfaced draught; `dive::flood_share`,
    `FLOOD_SHARE_SURFACED` 1/3, `FLOOD_SHARE_DEPTH` 26 m: "about
    1/3 surfaced, 1/2 around periscope depth, 3/4 by 30 m, approaching full deeper"; the
    exponential and its 26 m a *fit* through those points, within 0.01), in an ordinary
    and a crash dive alike; the full rate is the flood time above (VIIC 7.9 s, `FLOOD_TIME`, *fit* to the recorded crash dives).
    An ordinary dive floods at 0.3 of the crash dive's rate (`ORDINARY_FLOOD_SHARE`,
    *tuning*: the stock VIIC deck under at Standard in 20-30 s, P at slow under in 25-40 s;
    the same rate as 0.4 of the earlier 5.72 s),
    the crash dive at the full rate (`PhysicsState::main_flooded(id)`). The vents a crash
    dive opened stay open when a depth order ends it (P ordered while she is still going
    under): the tanks go on filling at the crash rate until full (`Row::crash_vents`,
    *our choice*), so she does not hang bow-down at the surface on half-full tanks.
  - *Blow ballast* (`Command::BlowBallast`, key `E`, the HUD's emergency surface; an
    ordinary surfacing is `Depth(0)`): the HP blow starts at any depth and goes on to 30 %
    flooded, as an ordinary surfacing
    (the same air moves
    less water deeper and more near the surface: × (10 + 6)/(10 + d), Boyle), the planes stay at full rise
    and the hull at up to 15° (`vertical::BLOW_PITCH_CAP`) until the bow is out, then she
    levels; the ordinary rise keeps `RISE_PITCH_CAP` 12.5° and eases off. Observed screenshots: blown from 60 m about 15° bow-up through 47 and 18 m (19 s
    apart), the bow breaking at 9 m 6 s later, nearly level 7 s after. Model (test
    `real_handling_response_crash_and_blow_angles`): 15.0°, 47 to 18 m in 15.5 s, 18 to
    9 m in 4.3 s at 15°, level 6.7 s later, up 57.7 s after the order from 61 m (blown on
    the way down to 70 m).
  - *Crash dive planes*: held at full dive from the order, eased linearly back to level
    over 10 m and level 10 m above the ordered crash depth (`vertical::crash_plane_share`,
    `CRASH_PLANES_LEVEL`, `CRASH_PLANES_EASE`; observed screenshots: hard over at 12 and
    41 m, nearly in line at 57 m, straight at 60 m of 70 m); the path follows the
    helmsman's rate throughout the crash dive, not the planes, so the descent keeps the
    observed about 1.2 m/s and she goes on sinking to the crash depth with the planes level
    (model, stock VIIC from 17 kt: bow planes 30° at 41 m, 9° at 57 m, 0° at 60 m; deepest
    70.02 m, settled at 70.00 m).
    The helmsman eases the descent as for any depth (`−error / DEPTH_TAU`, 16 s, braking
    share `CRASH_BRAKE_SHARE` 1.0): 1.2 m/s until about 50 m, 1.0 m/s at 58 m (observed
    1.0 m/s there, `notes/observed/handling/diving.md`). A depth order that ends the crash
    dive reaches the planes only after the planes' delay; until then the planesmen go on
    levelling her off for the crash depth (`vertical_step::crash_levelling`, the old
    target in `planes_target`), not holding the path she had at the order. Recorded P at
    58 m: 62, 64, 65 m every 5 s, then up; model (test
    `observed_crash_dive_and_periscope_depth`, from 60.2 m at the order) 64.2, 66.7,
    66.9 m, then up, within 2.7 m throughout (tolerance 5).
    A crash dive is ignored below `CrashDepth` (`vertical::crash_allowed`).
  - *Crash dive in shallow water* (`Tuning::crash_dive_keel`; OAE, stock none): with a
    known floor the crash dive levels off at floor − `PeriscopeDepth` − the minimum when
    that is shallower than its own level (`physics::crash_target`; the data's own example:
    50 m of sea, periscope depth 13 m, minimum 7 m: 30 m); when that is no deeper than
    periscope depth the order is refused with the depth under the keel ("Depth under keel
    is %.0f meters!", `CrewRefusal::ShallowCrashDive`). The minimum is OAE's global tuning
    file's `Minimum depth under keel crash dive` (*data*: 4 m) while its switch `Switch
    crash depth correction on or off` is on.
  - *Stern pitch cap*: near the surface the bow goes down no further than keeps the screws'
    hub 1 m under (about a blade's reach: the tips stay under too) plus half the sea's
    significant height (under the troughs) (`vertical::stern_pitch_cap`, `SCREW_COVER`,
    `SCREW_SEA_COVER` *guesses*; the screws'
    position from the model, `SubmarineParams::screws`, `data::model_screws`: the mean of
    the nodes named for the propellers). Observed: a crash dive reaches at
    most about 14° bow-down while she sinks bodily; the screws never clear the water for
    seconds; the stern never rears while the bow is still on the surface. Test
    `real_handling_response_dive_attitude` (all sets; VIIC, IIA, IXC, XXI; crash dive and
    P; from flank and slow): steepest 12°, the screws' hub never above the water.
  - *Periscope depth during a crash dive*: test `real_handling_response_crash_then_periscope`
    (stock VIIC, flank and slow, P 5/10/20/40 s after the crash order, deep water and a
    floor at 25 m): steepest 7-9° (P at 5-20 s) and 12° (at 40 s), the screws' hub at most
    1.0 m under the calm surface, level at periscope depth 28-33 s after P at 5-10 s, 22-27 s
    at 20 s, 49-63 s at 40 s (from about 25 m, or off the floor at 25 m); the test's limit
    80 s (*our limit*; the recorded P from 58 m was at 13-14 m about 70 s later).
  - *Diesels and motors* (`dive::step_changeover`; every time an *estimate*,
    `notes/observed/handling/dive-sequence.md`): a clock runs while she is past her
    `SurfaceDepth` and back while she is above it, 0 (fully surfaced) to 8 s (fully
    submerged, `SUBMERGE_TIME`; `PhysicsState::counts_submerged`). The original's gauge
    reads about `SurfaceDepth` surfaced, ours the model's draught, so in a dive she passes
    it leaving her surfaced trim (more than 0.5 m down, `SubmarineParams::surfaced`, the
    same test the crews going below use); otherwise she counts as above it within 1.5 m of
    the trim (`dive::RESTART_DIP`, *guess*: riding low while the last ballast is blown). Diving, the diesels' power fades evenly to none
    over the first 4 s (`DIESEL_FADE`); they stay engaged without power to 8 s; then
    nothing drives her for 5 s (`MOTOR_WAIT`) and the motors are engaged at once at the
    telegraph's setting (a crash dive's flank already rung). So full drive about 4 s,
    coasting from about 5 to 13 s, power again from about 13 s. While the diesels are
    engaged in a crash dive she holds the way she has instead of gathering more. Back
    above `SurfaceDepth` during the first 8 s the clock runs back and the diesels push again
    once it is under 4 s; back above during the wait, the wait starts over and the motors
    are not engaged. Surfacing has no wait: the motors drive at normal power until the
    clock is back at 0, then the diesels at full power at once. The thrust is the plant's
    power share × the screws' immersion; the shafts follow the throttle × power × the
    plant's `eng_rpm` (VIIC 480 / 290) about a second behind (`SHAFT_TAU`: almost still by
    7-8 s, at the motors' revolutions about 3 s after they engage); the battery drains only
    with the motors engaged, the diesels burn by the power they give. In the wait she
    coasts on a drag blended from the surfaced hull's (deck out) to the submerged hull's
    (tower under) (*our choice*). Off the diesels with
    the deck still out the motors drive against the surfaced hull's drag
    (`physics::surfaced_motor_speed`), under water at the submerged speed. Tests
    `changeover_diving_fades_waits_and_engages_the_motors`, `changeover_surfacing_has_no_pause`
    (`tests/it/physics.rs`), the odd cases in `dive.rs`; the recorded crash dive from 10 kn
    keeps within 1 kn of its 7, 6, 6, 6 kn at 20-36 s (`observed_crash_dive_and_periscope_depth`).
  - *Screws out of the water* give no push: the thrust (and the screws' wash over the
    rudder and stern planes) is scaled by the share of the blade disc under the water at
    the stern (the model's hub and blade reach, the wave surface and its slope;
    `step::screw_immersion`; test `screws_out_of_the_water_give_no_push`).
  - *The planes' drag*: under water the planes put over take way off, `v_d² = v² −
    deflection·u²` with `u` = 3.25 kn, no lower than 0.83 of `v` (`dive::PLANE_DRAG`,
    `PLANE_DRAG_FLOOR`, *tuning*): standard 6 kn level, 5.2 diving (0.89 m/s); flank 7.5
    level, 6.8 diving (1.2 m/s); slow 3, 2.5.
  - *Gun crews* never hold a dive: a dive or crash dive starts on the key whatever guns
    are manned (`OrderAcknowledged` in the tick of the key: the log line, the alarm call,
    the dive sequence and bell; the vents after the crew's delay, `ACK_CRASH` for a crash
    dive). The men at the guns and on the bridge stay at their posts until she leaves the
    surface (`SubmarineParams::surfaced`, the switch the crew's diving moves use), then go
    below to the quarters with no loss and their places empty; the engine crew moves from
    the diesel to the electric room likewise (`crew::model` `on_dive`). While she is down
    nobody may be sent to the bridge or the guns (`CrewRefusal::Submerged`, the data's
    line 715). Tests `a_crash_dive_with_gun_crews_on_deck_starts_at_once`,
    `a_crash_dive_takes_the_deck_crews_below_as_she_goes_under`,
    `the_recorded_crash_dive_with_and_without_guns_manned` (the recorded 6, 6, 7, 8, 13 m
    within 3.5 m, the same with guns manned).
  - *The packs* (`Tuning::dive_waits_for_transfer`, profile `[TORPEDOES]
    DiveWaitsForTransfer`: OAE and GWX on, stock off; *observed*): a surfaced boat moving
    torpedoes in from the deck canisters refuses a dive or crash dive
    (`physics::refuse_dives`, `SimEventKind::DiveRefused { unit, seconds, crash }`; the
    watch officer says the packs' "We must wait %2.0f minutes to dive.", the alarm line for
    a crash dive). Stock dives and pauses the transfer. With the packs' deck rules
    (`Tuning::external_reload`) a crash dive is an alarm that breaks the transfer off and
    waits the crew's securing time instead (`weapons.md`, "Deck containers under the packs'
    rules").
  - *Crew lines*: P (exactly the boat's `PeriscopeDepth`) is repeated as "Periscope
    depth", any other depth as "New depth N meters!" (`opensh` `speech::depth_order`).
  Measured (test `real_handling_response_dive_sequence`, all three sets; P from the
  surface at Standard; s from the order): stock VIIC deck under 26.0, fully under 43.2,
  periscope depth 48.1 at 13.6 kn, overshoot 0.11 m; at Flank 43.1 s; stopped 76.2 s;
  IID 30.3 s, IIA 42.0 s, IXC 59.0 s, XXI 47.7 s; from 50 m at Standard about 70 s, no
  blow. OAE IID 34.2, IIA 43.4, VIIC 60.7 (deck under 34.7), IXC 56.0 s (the VIIC and IXC
  about even, as observed in OAE); GWX IID 30.3, IIA 43.6, VIIC 46.3, IXC 50.9 s.
  P at slow (6.8 kn, stock VIIC): under after 35.2 s; sinking per 10 s from the order 0.4,
  0.4, 0.4, 0.6, 4.3, 1.3 m. Crash dive from flank (stock VIIC, 17 kn): 16.5 kn at 2 s,
  12.3 at 6 s, 9.2 at 10 s, 8.2 at 14 s, 7.7 at 20 s (observed screenshots: 15 to 8 kn
  in about 15 s). Before the sequence (the motors at the
  order, the planes and tanks as one lagged path, museum flood times): VIIC 43.2 s at
  6.1 kn, stopped never (held at 6.2 m), IIA 59.8 s, IID 38.0 s, IXC 63.1 s, XXI 39.6 s,
  from 50 m 63.4 s.
- *Drift*: `w_b = ±√(2g|F|/(ρ·C_D·L·B))`, C_D = 1 *(tuning)*: stopped 1 t heavy 0.21 m/s,
  5 t 0.48 m/s. Dynamic lift `c_L·u²·m_sub` (c_L = 0.0012 s²/m², *tuning*: 10 t at 6 kt)
  carries out-of-trim weight that works against the helmsman.
- *Out of trim*: damage water (`damage.flooding × R`), the dive (negative) tank (0.4 % of
  m_sub, *historical* 3.5 t, ± half of it about the trim at half full; flooded in 5 s,
  blown in 10 s; "The dive sequence")
  and the crew's trim: trim tanks (± 1.5 % of m_sub, *guess*; flooded at 100 kg/s, *guess*)
  and pumps (15 kg/s, *historical* 30–80 m³/h, × (1 − d/200 m) × pump health, *tuning*)
  work against the sea's suction and damage water. The crew trims for the suction at the
  deeper of where she is and the ordered depth (`vertical::trim_suction`, *our choice*): on
  the way down the tanks do not take in water for the strong suction just under the surface,
  which the slow pumps would then need minutes to put out (she came to periscope depth
  2.4–3.3° bow-up on the planes and stayed so for a minute and more). The planes' and hull's
  lift carries only what is left of the trim water less the suction, so a boat at a held
  depth sits level (under 0.3° from a minute after arriving, in calm and in 8 and 14 m/s
  seas; `periscope_depth_is_held_level_in_a_seaway`). A boat spawns trimmed for the sea. Damage
  water the pumps put overboard leaves the damage model's compartments
  (`take_pumped_out`, fullest first, together with the bilge pumps of "Damage"). Rigged for
  silent running the pumps stop, unless the boat sinks more than 20 m past the ordered depth
  (`SILENT_PUMP_SLIP`, *guess*) or loses a quarter of its reserve
  (`damage::SILENT_PUMP_LIMIT`, *guess*): then the crew pumps anyway until back within 5 m
  and under half the limit (`PhysicsState::pumps_anyway`). Running pumps are heard
  ("Acoustic sensors"; `pumping`). *Depth creep* (`Tuning::silent_depth_creep`; OAE, with
  its seepage, `Tuning::silent_seepage`): rigged for silent running below the seepage depth,
  a boat sinking past her ordered depth takes the ordered depth down with her (the gauge
  creeps down), so the crew never starts the pumps for the slip; only a slip within
  `CREEP_WINDOW` *(guess 2 m)* beyond the depth-reached band is followed, so a fresh order
  further off stands. The creep keeps the pack add-on's two known gauge faults
  (`physics::orders`): a blow ordered with the keel below the seepage depth still blows,
  but the gauge's ordered depth keeps its reading (`PhysicsState::helm`; `Row::gauge_held`,
  saved) until the next depth order or crash dive; and with the gauge's ordered depth below
  the seepage depth, a depth order shallower by up to `CREEP_REFUSE_WINDOW` *(our choice,
  10 m: the pack's example of 190 m after 200 m)* is dropped without a reply
  (`refuse_creep_orders`, before the orders are applied); a bigger step up, a deeper order,
  a blow and a crash dive go through. Stock and GWX: no creep, no faults (tests
  `tests/it/tuning.rs`, `silent_creep_*`).
- *Snorkel* (`Command::Snorkel(bool)`, review item 4): with the snorkel ordered up, the
  boat submerged, the keel at most the class's `SnorkelDepth` + 1 m (*data + tuning*) and
  at most 6 kt (*historical*: faster tore the mast), the diesels drive submerged: speed
  capped at min(electric flank, 6 kt) on the submerged hull, the battery charges as on the
  surface, the boat is as loud as on diesels. The head stands 1.5 m (*tuning*) above the
  calm sea at the snorkel depth; while the sea at midship (wave surface less the hull's
  heave) covers it the head valve is shut, and after 10 s shut (*tuning*) the diesels stop
  (electric drive) until it opens. Queries `snorkel_ordered`, `snorkelling`,
  `snorkel_valve_shut`. VIIC at 10 m keel, 4 kt (tests `tests/it/physics.rs`): a half-charged battery
  gains charge over 10 min; 13 m keel or 7.5 kt: no snorkel; flank ordered: 6.0 kt; the head valve
  stays open up to about 14 m/s wind (H_s 4.4 m) and shuts for a few seconds per crest at
  16 m/s; above about 17 m/s the sea's suction lifts the boat out of snorkel depth at 4 kt
  (keel 7.1 m; it stays on the snorkel there). Wind limits (`Tuning::snorkel_wind`, the
  pack's the patch settings file (data) `Val20`/`Val21`: OAE 10 / 13 m/s, GWX 10 / 15 m/s; stock none):
  above the first the engine room answers at most Ahead Slow while snorkelling (the order
  stands; VIIC 2.4 kt = 0.40 of the snorkel's 6 kt), above the second the snorkel cannot be
  used (tests `tests/it/battery.rs`).
- *Ballast*: vents flood the main tanks in 7.9 s at the full rate, a third of it near the
  surface (`dive::flood_share`) *(tuning to observed runs on the stock game at 1×,
  default realism, Type VIIC: crash-diving from 10 kn awash about 15 s, fully
  under about 25 s, model 13.5 s / 21.7 s; the observed crash dive from 10 kt, ordered a
  minute after surfacing, within 2.2 m point by point from its recorded start state
  (tolerance 3.5); a clean surfaced VIIC from 17 kt at
  periscope depth after 22.7 s, observed about 20 s; from flank the IXC 4.0 m behind the VIIC at 75 s and under
  5 s later, the IIA 1.9 m behind and under 2 s sooner (*observed*: the IXC a few metres
  behind, the IIA level or slightly ahead, under first); was 5.72 s, 13 s at a flat rate, 10 s, observed in the original
  stock game, `notes/observed/handling/diving.md`, and before that 22 s)*. Until the deck
  is under, the main tanks set how deep she floats (the planes add only their lift); she
  goes under once they are nearly full, so the time to periscope depth follows the tanks'
  state at the order. Surfacing: the
  boat rises bow up on the planes, the helmsman easing as for any depth with the deck out
  as his aim (1.3 m above the surfaced trim), and blows near the surface (above 6 m
  reference depth), or at once when the planes give less than 0.2 m/s or her out-of-trim weight (not
  the planes' own dive) sinks her faster than that; the blow waits 7.2 s after the order
  (`orders::BLOW_DELAY`; "Depth datum"). HP air blows 70 % of the tanks per minute at
  6 m reference depth (`AIR_BLOW_RATE`) *(observed in the original stock game,
  `notes/observed/handling/orders.md`: from periscope depth stopped she rises only about 3 m
  per 10 s; was 70 % in 20 s)*, × (10 + 6)/(10 + d) at other depths (Boyle: 1.6 × at the
  surface, less deeper); each m³ of tank costs `1 + d/10` m³ of free air (Boyle); capacity
  7.9 m³ free air per m³ of reserve *(historical: VIIC 800 m³)*, recharged on the surface
  at 2 m³/min per 800 *(historical)*. The HP air stops at 30 % flooded (she floats 0.39 m low,
  `EXHAUST_FLOAT`; she floats at `flood × AWASH_DEPTH`, `vertical::float_depth`); a boat
  heavy with damage water (her out-of-trim weight leaving her less than 10 % of the reserve
  of lift with the tanks blown that far, `BLOW_MARGIN`) is blown dry with HP air instead (`vertical::blow_stop`, *our choice*:
  the usual blow would leave her sinking or on the floor; test
  `a_flooded_boat_rests_on_the_floor_and_blows_off_it`), and once
  the deck is out the diesel exhaust blows alongside it and finishes: her waterline rises at
  0.05 m/s (`EXHAUST_RISE`), easing off as `√(sinkage / 1.3 m)` (`EXHAUST_EASE`;
  `vertical::exhaust_rate`) *(tuning to the recorded surfacing, `notes/observed/handling/diving.md`:
  from 12 m at 4 kt, surface and ahead full, the gauge at 12, 11, 8, 7, 6, 6, 6 m every
  10 s; *observed*, `notes/observed/handling/surfacing.md`: back at her
  waterline within about 30-40 s, anything left under 0.5 m; was 30 % → empty in 1 min,
  0.7 m low at 40 s)*. Model (test `surfacing_back_at_trim_within_forty_seconds`, stock
  VIIC; ahead full / stopped): 0.23 / 0.16 m low at 40 s, at her trim by about 60 s; the
  gauge 8, 5, 5, 5, 5 m at 20-60 s (the record 8, 7, 6, 6, 6: ours is up a few seconds
  early). The exhaust goes by time, not by way or sea. A boat riding low dives faster
  (less to flood). Ours is dry a minute after surfacing, but the recorded crash dive 66 s
  after a surfacing began on a 6 m gauge (a fresh boat reads 5 m): the tests that use it
  start with the tanks 75 % full, the least water at which she reads 6 m
  (`PhysicsState::set_main_flooded`; `notes/observed/handling/diving.md`), and the model
  follows that dive within 2.2 m (tolerance 3.5). The diesels take over once she counts as
  fully surfaced, 8 s after the keel rises past `SurfaceDepth` ("Diesels and motors").
  *Open:* a blow from deep, the emergency blow and surfacing with flooding are not
  recorded; the record's quick recovery stands for all of them.
  A heavy boat deep down may not have the air to come up.
- *Sea*: a dived boat does not move with the waves; a boat going
  under rides them less and less with the share of her waterplane still out
  (`simulation/sea.md`, Sea). Near-surface suction
  `ρ·L·B·k_p·(H_s/4)²·exp(−2k_p·d_axis)` pulls the boat up (C_s = 1, *tuning*; VIIC in a
  10 m/s wind: 2.0 t at a 9 m axis depth, 0.06 t at 30 m).
- `CrashDive` = ordered depth `CrashDepth` on the gauge's datum, the keel depth
  (`vertical::crash_level`; stock 70 m in every boat, OAE and GWX 80 m; no shallower than
  10 m below periscope depth, no deeper than `MaxDepth`) + telegraph flank. She slows as
  she nears it and settles there, no early levelling (*observed*); the helmsman's
  approach uses `CRASH_BRAKE_SHARE` 1.0 (0.35 for a normal depth), and the crash dive
  ends within 1 m of it. Ordered from deeper than `CrashDepth` it does nothing. While damage says a boat is sinking, physics leaves its depth and
  attitude alone.
