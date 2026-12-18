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
it: the `.sim`'s surfaced draught (the cfg's `Draft` where the `.sim` gives none), the same
datum the hull's buoyancy band starts from (twoteam/diving_spec_two_team.md 4.1 (A), one
datum: a boat at rest surfaced reads her surfaced draught). Stock: VIIC 4.8 m, IIA 3.8,
IID 3.9, IXC 4.7, XXI 6.3. **The model is placed by the datum** (twoteam/diving_spec_two_team.md
4.1, 3.1 (A; A? which box), round 7; `data::shift_model_points`,
`SubmarineParams::{model_shift, model_offset}`): the lowest point of its hull part (the
longest part; `data::model_keel`: VIIC 4.53, IIA 3.81, IID 3.78, IXC 4.95, XXI 5.67) at the
gauge's datum and its centre of gravity, at `fr_ratio` of the hull part's own box from the
box's aft end, on the reference point's line. So a surfaced stock VIIC at rest reads 4.8 m,
her model's lowest point is 4.8 m down and its own waterline (y = 0) 0.27 m under the sea
(IXC 0.25 m above, XXI 0.63 m under; the II boats' models also 1.5 m aft, their hull boxes
lying forward of the origin). The snapshot draws the model there (`UnitView::position`, the
model's origin), and the masts, tower top, snorkel head, screws, tube mouths and planes'
heights the simulation reads from the model are moved alike. The drawn model pitches and
rolls about the centre of gravity, which lies on the reference point's line below it by the
surfaced draught less `gc_height` (`snapshot::model_offset`; twoteam/answers_round9_boat.md
r7dive DIV 4.1 (A)). `SurfaceDepth` stays the
shallowest order (an order at or above it surfaces the boat).
Why B: observed figures (stock Type VIIC,
`notes/observed/handling/periscope-exposure.md`): surfaced she draws about 4½ m; at 12 m on the gauge
the surfaced waterline mark is about 7½ m under; the tower top, about 6 m above the
waterline, is about 1½ m under at periscope depth and breaks the surface at about 10½ m;
the attack head housed is about level with the bridge, 5 m above the waterline mark,
fully raised 2½-3 m clear of calm water. Placed by the datum the model's waterline mark lies
7.47 m under at 12 m on the gauge (observed about 7½), the tower top (5.72 m above the model's
waterline) breaks the surface at 10.25 m on the gauge and is 1.75 m under at 12 m (observed
about 10½ and 1½), and the raised attack head (5.26 m housed, 5 m travel) stands 2.8 m clear
(observed 2½-3). The
observed calm-sea readings agree: surfaced at a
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
- *Buoyancy* (twoteam/diving_spec_two_team.md 4.1, 9.5 (A), round 6; `vertical::{hull_sections,
  sections_at, band_buoyancy}`): the hull is **six sections**, at 3/8 of the length forward,
  two at 1/8 forward, two at 1/8 aft and 3/8 aft; the forward three share the `.sim`'s
  `fr_ratio` (stock 0.5) a third each, the aft three the rest; they lie a quarter and three
  quarters of the way from the centre of gravity (at `fr_ratio` of the length from the aft
  end) to each end, the length being the hull part's own box in the model
  (`SubmarineParams::section_length`; stock VIIC 67.4 m, IID 40.9 m against the cfg's 43.9;
  the cfg's `Length` without a model), so for another `fr_ratio` the forward places scale by
  2(1 − fr) and the aft ones by 2·fr and the hull still floats level (round 7 (A); every
  set's boats have ½). The half-full trim tanks carry no moment here (for a share other
  than ½ the original's would: none in the data). Each section's keel depth is the centre of gravity's depth (the gauge
  less `gc_height`) plus `gc_height`·cos θ less its place × sin θ; its buoyancy (in mass)
  is its share of the **band**: from nothing at no draught to the surfaced displacement at
  the surfaced draught, then on to the submerged displacement at the submerged draught
  (`.sim` `Surfaced`/`Submerged.displacement`, long tons; 1.14 × the surfaced where the data
  gives none), acting straight up at the middle of its immersed part (half its keel depth,
  at most half the submerged draught, above the keel). The **weight** acts at the centre of
  gravity: the `.sim`'s `mass` (long tons; 0 means the surfaced displacement) plus the water
  in the main ballast, the dive tank, the trim and any flooded compartment
  (`vertical::moving_mass`). So she floats level at her surfaced draught, settles through
  the band as the main tanks flood and is neutral with them full once the whole keel is past
  the submerged draught (a VIIC's 1.6 m band; `vertical::float_depth`); a stern lifted
  shallower than the bow loses its share and rights her near the surface.
- *Planes and the hull's motion* (`vertical::{bow_plane_share, stern_plane_share,
  ordered_pitch, plane_force, cross_flow, section_resistance, pitch_inertia}`,
  `vertical_step::{planes, motion}`; twoteam/diving_spec_two_team.md 3.1-3.4, 9.3-9.5
  (A), rounds 4 and 6): the **bow planes steer the depth**: full dive or rise at 4 m of depth
  error with no vertical speed, level when she sinks or rises at a sixteenth of the
  remaining error a second (`BOW_FULL_ERROR`, `BOW_LEVEL_TIME`), so she slows smoothly
  towards the depth with no fixed end distance. The **stern planes steer the hull's
  angle**: the ordered pitch is 14° bow down (or up) at 20 m or more of error, in
  proportion below, level on depth (`ORDERED_PITCH`, `ORDERED_PITCH_ERROR`); their order is
  `13⅓·sin(gap) − 100·q` (q the pitch rate in rad/s, + bow up), within full plane
  (`STERN_GAP_GAIN`, `STERN_RATE_GAIN`): full plane at about 4.3° of gap with the hull
  still, a pitch rate counting as about 7½ s of gap. Going astern the pairs swap tasks,
  the senses reversed. **Each pair pushes along its own normal** with the cross-flow at
  its place, `c = u·sin δ − v_n·cos δ` (`v_n` the hull's normal speed there, heave and
  pitching together), a force `c·(1 + |c|)·drag·m` (`drag` the `.sim`'s plane drag, stock
  0.025, `m` the `.sim`'s mass; 0.025 where the data gives none), the stern planes adding
  both screws' push (the step before's, newtons) × `prop_fact` × sin δ (stock VIIC 0.05;
  not cut out of the water), × the planes' health × the diving crew (≤ 1, *ours*: the crew
  model); the lift an eight-hundredth out of the water (`OUT_OF_WATER_SHARE`). **Each pair
  pushes at its place along the hull**: the own offset along the hull of the first model
  node the `.sim` names in `Front_diveplane`/`Rear_diveplane` `Objects` within the node it
  hangs under (the hull, in every set's boats), less the centre of gravity's place, which
  lies at `fr_ratio` of the hull part's own box from its aft end; at the centre of
  gravity's height, so the planes' height makes no moment (rounds 6 and 7 (A; A? which box,
  and a part nested under another node); `SubmarineParams::plane_places`,
  `data::plane_places`: stock VIIC 24.5 m forward and 28.9 m aft, IXC 28.2 / 28.9, XXI
  26.3 / 33.7, IIA 12.4 / 16.9 and IID 12.4 / 16.9 (from the origin 14.0 / 15.4: their hull
  boxes lie 1.2-1.5 m forward of it); with no node found the pair pushes at the centre of
  gravity, no moment: OAE's Class600 and XXIII). Their part along her axis is their drag (9.3 (A)): it takes way off,
  `−f·sin δ` over her mass.
  **The hull** heaves and pitches as a body (9.5 (A), round 6): its mass is the weight
  above (the `.sim`'s mass and all the water; no added mass; a full VIIC about 879 000 kg),
  its pitch inertia that mass × (length² + submerged draught²)/12 (nothing halved). Its
  normal speed and pitch rate change by the planes' forces, the sections' buoyancy at their
  places and heights against the weight at the centre of gravity, and each section's
  resistance along each axis from the flow along that axis alone (9.4 (A), round 6): the
  up-and-down resistance `−c·m·share·v(1 + |v|)` at the section's own normal speed (`c` the
  `.sim`'s `UD` line blended from surfaced (0.1) to submerged (0.15) by the section's keel
  depth between the two draughts; 0.1 / 0.15 where the data gives none), and the
  resistance ahead (`step::surge`, "Diesels and motors") acting at the section's buoyancy
  point, so under water it pitches her bow up, the more the faster she goes (stock VIIC
  0.8 m above the centre of gravity: at 12½ kt about 2½° of the hull's righting, at 7 kt
  ¾°). No section's resistance more than stops its own motion within a step
  (`vertical::no_overshoot`). Submerged the buoyancy at half the submerged draught over the
  weight at `gc_height` rights her (stock VIIC 0.8 m). **No cap on the path angle, the
  pitch or the vertical speed**: 14° is the angle ordered, and the bow planes' moment at
  their place carries a crash dive past it: in a deep dive the bow planes stay at full dive
  most of the way and the stern planes reach full rise only about 4.3° past the wanted 14°,
  so she can settle up to about 18° (round 7 (A; A? the degree or two against the observed
  14°); stock VIIC from flank 16.1° at its steepest, settling at 14.2°; rises up to about
  14½°); the screws' hub stays at least 1.45 m under
  the calm surface in a crash dive from flank. After a depth order given submerged the planes stay
  where they are for 7.2 s (`orders::PLANES_DELAY`, "Order execution"; 5 s for an order
  to surface, `SURFACE_PLANES_DELAY`, whose blow waits 7.2 s, `BLOW_DELAY`; a newer depth
  order meanwhile keeps them at least 4 s more, `PLANES_REORDER_DELAY`); under water the
  vents and the dive tank answer the order at once; on the surface the vents and the
  planes act at once, with the tower still out after half the delay. The specification
  puts the dead time of a dive in the bow planes' rigging, the slow flood near the surface
  and the rising resistance (3.1 (A?)); those are built, and the submerged delay stays
  fitted to the observed maintain-depth runs (*tuning*).
- *The dive sequence* (`physics::dive`; observed account,
  `notes/observed/handling/dive-sequence.md`). A make-depth order (P or a dial click; the crash dive
  stays its own order) runs as a sequence of plane, tank and engine states, all in
  `Row` and saved:
  - *Planes* (`PhysicsState::planes(id)` = [bow, stern] in rad, + rise; Snapshot
    `UnitView::planes`): the planesmen set them by the laws above (`MAX_PLANE_ANGLE` 30°
    × the share) and they slew there at 3°/s at every depth and speed, bow and stern alike
    in every boat (`STERN_PLANE_RATE`, `BOW_PLANE_RATE`; twoteam/diving_spec_two_team.md
    3.1 (A); the observer: about 10 s to the 30° stop).
  - *Bow planes* (`PhysicsState::bow_planes_out(id)` 0 folded … 1 rigged out; Snapshot
    `UnitView::bow_planes_out`): folded while surfaced; they rig out over 8 s
    (`BOW_UNFOLD_TIME`, *observed*) when a dive is ordered, the boat is submerged or the
    main ballast holds any water, and act only once fully out; they fold again on the
    surface only once exactly level and with the main ballast completely empty
    (`BOW_FOLD_ANGLE`, `dive::rig_bow_planes`; twoteam/diving_spec_two_team.md 3.7 (A)).
  - *Dive tank* (the negative tank; `PhysicsState::dive_tank(id)` 0..1, half at trim,
    `DIVE_TANK_TRIM`; twoteam/diving_spec_two_team.md 2.1, 2.4, 3.5, 3.6, 4.4 (A)): a tenth
    of the reserve (`vertical::DIVE_TANK_SHARE`), so full or empty she is heavy or light by
    a twentieth of it (stock VIIC 5.2 t). A depth order orders it full (deeper than the keel)
    or empty (shallower) for one step; from then on the depth keeping sets its wanted
    fill afresh every step (`dive::ordinary_tank_wanted`; 2.4, 3.5 (A), round 4): the
    signal is `error/12 m + 0.1·w/kt` (w the vertical speed, rising +; about 5.1 m/s for
    full), × `10 m/keel` deeper than 10 m, kept within ±1 and only then divided by
    `1 + 2·kt` (her own speed along her axis); within a twentieth (`KEEPING_DEAD_BAND`) it
    counts as nothing and the wanted fill is exactly half, otherwise half + half × the
    signal: a 1 m deeper order wants about 0.54 stopped at 10 m or shallower and half at
    4 kt. In an ordinary order the
    pumps alone fill and empty it, 25 kg/s near the surface falling to nothing at 180 m
    × the pumps' health (`DIVE_PUMP_RATE`, `dive_pump_rate`); too deep for them it floods
    through its vent. *Fast mode* (`Row::fast_tank`; a crash dive, the reset of "maintain"):
    the vent floods up to 1 000 kg/s × the sea pressure's share (`DIVE_VENT_RATE`; a VIIC
    from half to full in about 15 s near the surface) and compressed air empties it; in a
    crash dive in proportion to the same signal (full at 20 m to go or 1 m/s; dead band a
    tenth, `dive::fast_tank_flow`), blown back towards half, never below; once at exactly
    half the boat returns to ordinary depth keeping. *Maintain current depth* (an order to
    the depth she is at, within `MAINTAIN_MATCH` 0.25 m, a stand-in the specification
    allows for its exact comparison; 3.6 (A?)) orders it to half, fast when more than a fifth of its range away
    (`MAINTAIN_FAST_SHARE`). **The crash dive's fault** (stock): an ordinary order given
    before the fast mode ends ends it at once with the tank as it is, and the pumps need
    minutes to empty it (up to 5 t at 25 kg/s), so the boat hangs heavy past the new
    order: a stock VIIC ordered to periscope depth 20 s into a crash dive (some 20 m down)
    hangs 1-2 m deep for about two minutes, level within a metre of the depth only after
    some 120 s, as the recorded boat hung at 13-14 m for 12 m. **The packs' fix**
    (`Tuning::crash_tank_fix`, profile `[DIVING] CrashDiveTankFix`, on in OAE and GWX as
    shipped; 4.4 (A)): the tank is set to half at once (level at periscope depth 30-55 s
    after an order up to 20 s into the dive, 85-90 s from some 45 m). At the surface and at the end of an emergency blow it is ordered to half (the
    emergency only lowers it).
  - *Main ballast*: ordered to a share of full for a depth order: (ordered − surfaced
    draught) / (1.2 × submerged draught − surfaced draught), between empty and full
    (`SubmarineParams::ballast_share`; twoteam/diving_spec_two_team.md 2.3 (A), as the
    round-6 answer reckons it: Class600's 12 m order gives about 0.58): deep orders
    fill it, an order not much deeper than the hull leaves it part full and she rides low
    (1.5 (A?)), one shallower than the surfaced draught empties it. "Maintain" keeps it as it
    is shallower than the submerged draught and fills it below. The vents let water in at
    the `.sim`'s `ManBT_flood_speed` read as litres a second (the full rate: a VIIC's
    104 long tons in 10.6 s, `SubmarineHandling::flood_time`) times the sea pressure's share at the
    keel, `flood_share(k) = k / (k + 10.3 m)` (`dive::flood_share`: about 1/3 at 5 m, 1/2 at
    12 m, 3/4 at 30 m, 0.9 at 100 m), a crash dive and an ordinary dive at the same rate
    (2.2 (A)).
  - *Orders shallower than the hull* (1.5 (A), round 4): an order at or shallower than the
    submerged draught is dropped once the keel's highest point (the keel depth less 0.4 of
    the length × sin of the pitch, `HULL_HIGH_POINT`) is shallower than the submerged
    draught (`SubmarineParams::at_hull_order`): the depth order no longer steers, the
    planes go to level and the dive tank back to half; the main ballast keeps the order's
    share. A boat spawned surfaced is on the surface order. A boat whose submerged draught
    lies deeper than an order cannot hold it (round 6 (A)): OAE's and GWX's Class600, S,
    T, Gato and XXIII (submerged draughts 14-25 m) ordered to the default 12 m from the
    surface rest at a keel of 9.3-10.6 m (Class600 10.3 m), the scopes clear; OAE's and
    GWX's VIIF reads a surfaced draught of 12 m (submerged 13 m) and floats at her 12 m
    order.
  - *Ordinary surfacing* (`Depth(0)`, any order shallower than the surfaced draught; 5.1
    (A)): after `BLOW_DELAY` the main ballast is blown by the diesels' exhaust with the
    screws on the diesels (fully surfaced) and the keel above 10.3 m (`EXHAUST_DEPTH`):
    600 l/s per screw at full over the sea pressure (`EXHAUST_PER_SCREW`,
    `vertical::exhaust_rate`), each screw at the revolutions the telegraph's share `s` of
    the diesels' top speed `V` needs, `r³ = s²(1 + s·V)/(1 + V)` (stock `AheadFull` 0.94,
    `AheadStandard` 0.80, `AheadSlow` 0.40: 0.94, 0.81, 0.42 of the revolutions; nothing at
    stop; a declutched charging diesel's at full; astern A?, `vertical_step::exhaust_screws`;
    rounds 4 and 8), and by
    compressed air at no more than 12 atm (`ORDINARY_BLOW_PRESSURE`) only with the keel
    shallower than 2.5 × the submerged draught (`AIR_BLOW_LINE`, A?), and not while the
    exhaust gives more than 300 kg/s; air blows `100 × (supply − p)/p` kg/s against the sea
    pressure `p = 1 + keel/10.3` atm (`vertical::air_blow_rate`: 700 kg/s near the surface,
    500 at 10 m, 300 at 20 m). Deeper she comes up on the planes and the dive tank. These
    are the only blows: nothing blows faster near the surface, no blower, no draining
    (twoteam/answers_round8_dive.md r6dive DIV 5.1 (A)): a stock VIIC blows 640-720 kg/s at
    Stop and 700-770 at Full at keels of 6.4-4.8 m, 0.6-0.7 % of the main ballast a second,
    and is within 0.5 m of her 4.8 m about 100-120 s after floating with full tanks. Once
    the keel's highest point is above the submerged draught the order is dropped and the
    dive tank goes back to half ("Orders shallower than the hull").
  - *Emergency blow* (`Command::BlowBallast`, key `E`; 5.2 (A)): the main ballast is blown
    at the store's full pressure at any depth (about 2 900 kg/s at 60 m from a full store)
    down to 0.9 full when started above it, else until empty (`Row::fast_blow`,
    `EMERGENCY_FAST_SHARE`); then the ordinary blow. The dive tank is only lowered.
  - *Compressed air* (`PhysicsState::air`; 5.3-5.5 (A)): the store holds 205 atm
    (`AIR_STORE_PRESSURE`); blowing a share of the main ballast costs that share × about
    22.4 × the sea pressure in atm, the store sized so the whole main ballast blown at
    exactly 80 m takes it from 205 atm to the sea's there (`vertical::air_cost`,
    `air_cost_factor`, `AIR_COST_DEPTH`; 5.3 (A), round 4: about 22 atm at the surface, 44
    at 10 m, 196 at 80 m for the whole main ballast); a blow does
    nothing while the store's pressure is below the sea's. Without the realism option the
    store stays full. The compressor runs whenever she counts as surfaced (snorkel
    included).
  - *Crash dive planes*: the same laws as any depth order (3.2, 3.3), the dive tank
    steering the depth fast (above). A depth order that ends the crash dive reaches the
    planes only after the planes' delay; until then the planesmen go on levelling her off
    for the crash depth (`vertical_step::crash_levelling`, the old target in
    `planes_target`). A crash dive is ignored at `CrashDepth` or below it
    (`vertical::crash_allowed`; 1.2 (A)).
  - *Dive* (the `D` key, `Action::Dive`): an order on down towards the class's `MaxDepth`
    (*data*); the boat does not stop by herself before it (the observer: `D` kept her
    diving to 139 m, `notes/observed/handling/diving.md`; twoteam/diving_spec_two_team.md
    1.2 (A)). Without a `MaxDepth` the ordered depth goes 10 m deeper.
  - *Crash dive in shallow water* (`Tuning::crash_dive_keel`; OAE, stock none): with a
    known floor the crash dive levels off at the sea depth less the minimum (never below
    nothing) when that is shallower than its own level (`physics::crash_target`: 50 m of
    sea and the 4 m minimum give 46 m); when that is shallower than periscope depth the
    order is refused, and the player hears only "We're in shallow waters, sir!" (string
    4409, `CrewRefusal::ShallowCrashDive`; twoteam/diving_spec_two_team.md 4.6 (A),
    re-checked against the tuning file's own comment and example, which also take off the
    periscope depth: the spec's reading is what the pack does). The minimum is OAE's global tuning
    file's `Minimum depth under keel crash dive` (*data*: 4 m) while its switch `Switch
    crash depth correction on or off` is on.
  - *No stern pitch cap* (round 6: the planes' places, the whole mass and the pitch
    inertia replace it): the screws' position from the model (`SubmarineParams::screws`,
    `data::model_screws`: the mean of the nodes named for the propellers) only sets their
    immersion. Observed: a crash dive reaches at most about 14° bow-down while she sinks
    bodily; the screws never clear the water for seconds; the stern never rears while the
    bow is still on the surface. Stock VIIC from flank: steepest 16.1°, the hub at least
    1.45 m under. Test `real_handling_response_dive_attitude` (all sets; VIIC, IIA, IXC,
    XXI; crash dive and P; from flank and slow).
  - *Periscope depth during a crash dive*: test `real_handling_response_crash_then_periscope`
    (stock VIIC, flank and slow, P 5/10/20/40 s after the crash order, deep water and a
    floor at 25 m): with the round-6 hull, deep at flank, steepest 3.3° (P at 5-10 s), 10.7°
    (20 s) and 16.1° (40 s), the screws' hub at least 1.45 m under the calm surface, level at
    periscope depth 35-44 s after P at 5-10 s but 123 s at 20 s (the stock fault, 4.4 (A);
    the packs 41-49 s) and 142 s at 40 s (the recorded P from 58 m was at 13-14 m about
    70 s later; the steepest asserted at 17° at most).
  - *Diesels and motors* (`dive::step_changeover`; twoteam/diving_spec_two_team.md 4.1 (A),
    whose times agree with `notes/observed/handling/dive-sequence.md`): a clock runs while
    the keel is below the engines' line and back while she is above it, 0 (fully surfaced)
    to 8 s (fully submerged, `SUBMERGE_TIME`; `PhysicsState::counts_submerged`). The line is
    the `.sim`'s submerged draught + 1.5 m (`SubmarineParams::engines_line`; where the
    `.sim` gives 0, the hull's height keel to tower top stands in), both ways alike with no
    dip: stock VIIC and IXC 7.9 m, IIA 6.9 m, XXI 9.5 m. Diving, the diesels' power fades evenly to none
    over the first 4 s (`DIESEL_FADE`); they stay engaged without power to 8 s; then
    nothing drives her for 5 s (`MOTOR_WAIT`) and the motors are engaged at once at the
    telegraph's setting. So full drive about 4 s, coasting from about 5 to 13 s, power
    again from about 13 s. **The crash dive rings ahead flank** together with its depth
    order (full diesel power until the diesels fade, then the motors at flank; nothing when
    the keel is already at the crash depth); an ordinary dive leaves the telegraph alone
    (1.2, 4.1, 4.4 (A), round 4). **The hull's resistance rises as she goes under** while
    the diesels still push (4.1, 9.4 (A), round 6; `step::surge`): each of the six sections
    meets `k·u·(1 + u)` × its share, `k` passing from the surfaced to the submerged value
    as its own keel depth goes from the surfaced to the submerged draught (× the share of
    it in the water); `k = P/((V + 1)·V²)` from the engines' power and top speed, diesels
    surfaced and motors submerged (`vertical::ahead_coefficients`: stock VIIC about 2⅓
    times as much submerged; the `.sim`'s `FR` line × the mass where a plant gives no
    power; with neither, a hull reaching her top speed in about 90 s, *ours*, for
    hand-built boats). **The screws** turn for the plant's own law: the wanted revolutions
    `r` solve `r³ = k·v_o²(1 + v_o)/P` at the ordered speed `v_o` (the throttle × the
    plant's top speed, × the astern share astern), within the damage, battery and boost
    caps; their power `share·P·r³` follows it about a second behind (`SHAFT_TAU`), and the
    push is that power × the screws' immersion over the speed through the water (at least
    0.1 m/s), capped at the `.sim`'s `max_force` × the weight where it is not 0 (stock 0:
    no cap). So with the telegraph held the push is the ordered speed's resistance × the
    ordered over the actual speed: about 12½ kt at full diesel power once under, about
    7½ kt from 10 kt, 10-11 kt on the motors with the deck out. Back
    above the line during the first 8 s the clock runs back and the diesels push again
    once it is under 4 s; back above during the wait, the wait starts over and the motors
    are not engaged. Surfacing has no wait: the motors drive at normal power until the
    clock is back at 0, then the diesels at full power at once. The shafts follow the throttle × power × the
    plant's `eng_rpm` (VIIC 480 / 290) about a second behind (`SHAFT_TAU`: almost still by
    7-8 s, at the motors' revolutions about 3 s after they engage); the battery drains only
    with the motors engaged, the diesels burn by the power they give. In the wait she
    coasts on the same blended resistance. Tests
    `changeover_diving_fades_waits_and_engages_the_motors`, `changeover_surfacing_has_no_pause`
    (`tests/it/physics.rs`), the odd cases in `dive.rs`; the recorded crash dive from 10 kn
    keeps within 2 kn of its 6 (5.7-6.3 kn at 31-36 s; `observed_crash_dive_and_periscope_depth`).
  - *Screws out of the water* give no push: the thrust (and the screws' wash over the
    rudder and stern planes) is scaled by the share of the blade disc under the water at
    the stern (the model's hub and blade reach, the wave surface and its slope;
    `step::screw_immersion`; test `screws_out_of_the_water_give_no_push`).
  - *The planes' drag* is part of their force (9.3 (A), round 4; "Planes and the hull's
    motion" above): put over at a VIIC's flank on the motors they take her from 7.6 to
    about 7.3 kt diving deep.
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
    within 6.5 m, ours about 5 m behind at 20 s; the same with guns manned).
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
  surface at Standard; s from the order; the round-7 hull): stock VIIC deck under 18.7,
  fully under 40.7, periscope depth 63.0 at 6.0 kn (observed 40-60 s), no overshoot; at
  Flank 59.7 s; stopped 115.1 s; IID 79.3 s, IIA 155.1 s, IXC 80.4 s, XXI 56.7 s; from 50 m
  at Standard 96.2 s, no blow. Earlier figures of the packs (before the round-6 hull): OAE
  IID 34.2, IIA 43.4, VIIC 60.7, IXC 56.0 s; GWX IID 30.3, IIA 43.6, VIIC 46.3, IXC 50.9 s.
  P at slow (stock VIIC): under after 25.0 s (observed 32.5); sinking per 10 s from the
  order 0.4, 0.7, 0.7, 1.6, 1.5, 0.9 m; within 0.5 m of 12 m after 100 s. Crash dive from flank (stock VIIC, 17 kn): 16.5 kn at 2 s,
  12.3 at 6 s, 9.2 at 10 s, 8.2 at 14 s, 7.7 at 20 s (observed screenshots: 15 to 8 kn
  in about 15 s). Before the sequence (the motors at the
  order, the planes and tanks as one lagged path, museum flood times): VIIC 43.2 s at
  6.1 kn, stopped never (held at 6.2 m), IIA 59.8 s, IID 38.0 s, IXC 63.1 s, XXI 39.6 s,
  from 50 m 63.4 s.
- *Drift*: `w_b = ±√(2g|F|/(ρ·C_D·L·B))`, C_D = 1 *(tuning)*: stopped 1 t heavy 0.21 m/s,
  5 t 0.48 m/s. Dynamic lift `c_L·u²·m_sub` (c_L = 0.0012 s²/m², *tuning*: 10 t at 6 kt)
  carries out-of-trim weight that works against the helmsman.
- *Out of trim*: damage water (`damage.flooding × R`), the dive (negative) tank (± a
  twentieth of the reserve about the trim at half full; "The dive sequence")
  and the crew's trim: trim tanks (± 1.5 % of m_sub, *guess*; flooded at 100 kg/s, *guess*)
  and pumps (15 kg/s, *historical* 30–80 m³/h, × (1 − d/200 m) × pump health, *tuning*)
  work against damage water. No suction of the waves pulls her up near the surface and
  nobody trims for one (twoteam/diving_spec_two_team.md 10.3 (A?)); a boat at a held depth
  sits level (`periscope_depth_is_held_level_in_a_seaway`). A boat spawns trimmed. Damage
  water the pumps put overboard leaves the damage model's compartments
  (`take_pumped_out`, fullest first, together with the bilge pumps of "Damage"). Rigged for
  silent running the pumps stop, unless the boat sinks more than 20 m past the ordered depth
  (`SILENT_PUMP_SLIP`, *guess*) or loses a quarter of its reserve
  (`damage::SILENT_PUMP_LIMIT`, *guess*): then the crew pumps anyway until back within 5 m
  and under half the limit (`PhysicsState::pumps_anyway`). Running pumps are heard
  ("Acoustic sensors"; `pumping`). *Depth creep* (`Tuning::silent_depth_creep`; OAE, GWX ships it off; twoteam/diving_spec_two_team.md
  11.5 (A?)): rigged for silent running with the keel below the seepage depth
  (`Tuning::silent_seepage`, 100 m) the ordered depth itself grows, 0.0025 m/s at up to
  1.8 kt and 0.001 m/s at up to 3.3 kt, nothing faster, to 300 m at most
  (`vertical::{creep_rate, CREEP_MAX_DEPTH}`; about 9 m an hour at the slowest). At up to
  1.8 kt any shallower depth order is put back to the crept depth at once
  (`refuse_creep_orders`, before the orders are applied; no reply, *our choice*), and an
  emergency blow still blows while the gauge keeps the crept depth (`Row::gauge_held`,
  saved) until the next depth order; a deeper order and a crash dive go through. Stock and
  GWX: no creep (tests `tests/it/tuning.rs`, `silent_creep_*`).
- *Snorkel* (`Command::Snorkel(bool)`, review item 4): with the snorkel ordered up, the
  boat submerged and the snorkel head still above the calm sea (twoteam/diving_spec_two_team.md
  6.1 (A)): the keel no deeper than the head's line (`SubmarineParams::snorkel_line`), the
  deeper of the normal engines' line and the gauge's datum plus the head's height above the
  surfaced waterline (twoteam/answers_round9_boat.md confB DIV 6.1 (A; A? for each boat's
  figure)). The head comes from the model that carries the snorkel's extensible entry: the
  boat's own (its top plus its travel), or the equipment the `.eqp` mounts on the `SNK`
  point (the stock and OAE VII and IX): the mounting place's height plus the top of the
  equipment's own upright box plus its travel (a folding mast counts raised;
  `SubmarineParams::snorkel_head`). Lines (keel): stock VIIC and VIIB 12.3 m, IXB and IXC
  14.8 m, IXD2 15.3 m, XXI 16.6 m (head 10.3 m); OAE VIIC 14.6 m, IXC 14.5 m, XXI 16.7 m.
  Boats whose snorkel head we do not find (GWX's VII and IX: their snorkel's entry is not
  among the extensible parts we assemble) keep `SnorkelDepth` + 1.5 m (*ours*, A?). The chief's refusal
  ("Snorkel not available!") uses the same line,
  the diesels drive submerged at any speed: stock has no snorkel speed limit and the
  diesels give their full power (twoteam/diving_spec_two_team.md 6.2 (A)), so flank on the
  snorkel is the diesels' power against the submerged resistance `k·u·(1 + u)` the motors'
  power and top speed imply (`physics::snorkel_top_speed`, `step::speed_at_power`; 4.1,
  9.4 (A), round 4; stock VIIC 12.7 kn);
  the battery charges as on the
  surface, the boat is as loud as on diesels and counts as surfaced (the compressor runs).
  The head stands 1.5 m (*tuning*) above the calm sea at the snorkel depth; the waves at
  the head play no part: no head valve, no cut-out (spec 6.1 (A?)). The top speed is the
  submerged hull's wherever the engines' line lies. Queries `snorkel_ordered`,
  `snorkelling`. VIIC at 10 m keel, 4 kt (tests `tests/it/physics.rs`): a half-charged
  battery gains charge over 10 min; 13 m keel: no snorkel; 7.5 kt: snorkelling; flank
  ordered: the 12.7 kn; in a 16 m/s sea she snorkels on. *Snorkel rule* (`Tuning::snorkel_wind`, the
  packs' executable patch; its winds from the patch settings file (data) `Val20`/`Val21`;
  on in OAE (10 / 13 m/s), off as GWX ships it (its file holds 10 / 15), none in stock:
  profile `[DIVING] SnorkelRule`; twoteam/diving_spec_two_team.md 6.3 (A)): after 20 s on
  the snorkel's diesels with the keel deeper than 10 m (`Row::snorkel_time`,
  `vertical::SNORKEL_RULE_DELAY`, `SNORKEL_RULE_DEPTH`) the engine room holds the
  telegraph to 0.45 of the snorkel's flank, which is the diesels' surfaced flank power
  through the submerged hull (VIIC 5.5 kn), above the first wind 0.25, above the second
  to telegraph 0: the snorkel stays up, the diesels keep running and the battery keeps
  charging (`vertical::snorkel_cap`); the order stands (twoteam/diving_spec_two_team.md
  6.3 (A); tests `tests/it/battery.rs`).
- *Ballast*: vents flood the main tanks at `ManBT_flood_speed` (VIIC 10.4 s at the full
  rate) times the sea pressure's share (above). Timings with the specification's rules
  (`tests/it/physics.rs`, stock-valued VIIC): a clean surfaced VIIC at periscope depth from
  12 kt after 20 s and from 17 kt after 19 s (observed about 20 s); the observed crash
  dive from 10 kt, ordered a minute after surfacing, within 2.5 m point by point from its
  recorded start state (tolerance 3.5), the hull's rising resistance taking her way off as
  she goes under; the recorded dive from periscope depth within 2.75 m (tolerance 4.5) and
  the rise from 145 m within 2.1 m (tolerance 4). Open (the analysis team's question list,
  dive2): the crash dive from flank keeps 17 kt until the deck is under (about 30 s; the
  record 11 kt at 20 s), the slow dive sinks faster than recorded (26 / 44 m at 78 / 156 s
  against 16 / 32). The ordinary surfacing rides about 1 m low at 40 s and is back within
  0.5 m of her waterline after about two minutes on the specification's blow rates, which
  the analysis team confirms (twoteam/answers_round7_dive.md, answers_round8_dive.md r6dive
  DIV 5.1 (A)); the record's 30-40 s they read as the change to the diesels (the keel above
  the engines' line, 7.9 m, and the 8 s after; A?), kept in
  `notes/observed/handling/surfacing.md`. The tests that use the recorded crash
  dive start with the tanks 75 % full, the least water at which she reads 6 m
  (`PhysicsState::set_main_flooded`; `notes/observed/handling/diving.md`). The diesels
  take over once she counts as fully surfaced, 8 s after the keel rises past the
  engines' line ("Diesels and motors").
  *Open:* a blow from deep, the emergency blow and surfacing with flooding are not
  recorded. A boat heavier than a tenth of her reserve at depth does not come up on an
  emergency blow (5.2: the fast blow stops at nine tenths full) unless her planes lift her
  within the ordinary blow's line.
- *Sea*: a dived boat does not move with the waves; a boat going
  under rides them less and less with the share of her waterplane still out
  (`simulation/sea.md`, Sea). No near-surface suction (twoteam/diving_spec_two_team.md
  10.3 (A?)).
- `CrashDive` = ordered depth `CrashDepth` on the gauge's datum, the keel depth
  (`vertical::crash_level`; per boat from the class's data: stock 70 m in every boat, OAE
  70 m but the VIIC 80, GWX 80 m in the VIIB, VIIC and IX, 70 in the II and XXI; no
  shallower than 10 m below periscope depth, no deeper than `MaxDepth`) + telegraph flank,
  which the engine room takes up only when the motors engage: on the diesels the throttle
  stays where it was (twoteam/diving_spec_two_team.md 4.1, 4.4 (A?)). She slows as she
  nears it on the bow planes' law and settles there, and the crash dive ends within 1 m of
  it. Ordered at `CrashDepth` or deeper it does nothing. While damage says a boat is sinking, physics leaves its depth and
  attitude alone.
