# Physics: depth, the dive sequence

- *The dive sequence* (`physics::dive`). A make-depth order (P or a dial click; the crash dive
  stays its own order) runs as a sequence of plane, tank and engine states, all in
  `Row` and saved:
  - *Planes* (`PhysicsState::planes(id)` = [bow, stern] in rad, + rise; Snapshot
    `UnitView::planes`): the planesmen set them by the laws above (`MAX_PLANE_ANGLE` 30°
    × the share) and they slew there at 3°/s at every depth and speed, bow and stern alike
    in every boat (`STERN_PLANE_RATE`, `BOW_PLANE_RATE`; about 10 s to the
    30° stop).
  - *Bow planes* (`PhysicsState::bow_planes_out(id)` 0 folded … 1 rigged out; Snapshot
    `UnitView::bow_planes_out`): folded while surfaced; they rig out over 8 s
    (`BOW_UNFOLD_TIME`) when a dive is ordered, the boat is submerged or the
    main ballast holds any water, and act only once fully out; they fold again on the
    surface only once exactly level and with the main ballast completely empty
    (`BOW_FOLD_ANGLE`, `dive::rig_bow_planes`).
  - *Dive tank* (the negative tank; `PhysicsState::dive_tank(id)` 0..1, half at trim,
    `DIVE_TANK_TRIM`): a tenth
    of the reserve (`vertical::DIVE_TANK_SHARE`), so full or empty she is heavy or light by
    a twentieth of it (stock VIIC 5.2 t). A depth order orders it full (deeper than the keel)
    or empty (shallower) for one step; from then on the depth keeping sets its wanted
    fill afresh every step (`dive::ordinary_tank_wanted`): the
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
    the depth she is at, within `MAINTAIN_MATCH` 0.25 m, a stand-in for an exact
    comparison) orders it to half, fast when more than a fifth of its range away
    (`MAINTAIN_FAST_SHARE`). **The crash dive's fault** (stock): an ordinary order given
    before the fast mode ends ends it at once with the tank as it is, and the pumps need
    minutes to empty it (up to 5 t at 25 kg/s), so the boat hangs heavy past the new
    order: a stock VIIC ordered to periscope depth 20 s into a crash dive (some 20 m down)
    hangs 1-2 m deep for about two minutes, level within a metre of the depth only after
    some 120 s, as the reference boat hung at 13-14 m for 12 m. **The packs' fix**
    (`Tuning::crash_tank_fix`, profile `[DIVING] CrashDiveTankFix`, on in OAE and GWX as
    shipped): the tank is set to half at once (level at periscope depth 30-55 s
    after an order up to 20 s into the dive, 85-90 s from some 45 m). At the surface and at the end of an emergency blow it is ordered to half (the
    emergency only lowers it).
  - *Main ballast*: ordered to a share of full for a depth order: (ordered − surfaced
    draught) / (1.2 × submerged draught − surfaced draught), between empty and full
    (`SubmarineParams::ballast_share`; Class600's 12 m order gives about 0.58): deep orders
    fill it, an order not much deeper than the hull leaves it part full and she rides low,
    one shallower than the surfaced draught empties it. A periscope-depth order fills it in
    every stock boat (stock VIIC: (12 − 4.8) / (7.68 − 4.8), well past full) and the packs'
    own; boats whose `.sim` submerged draught lies at or below periscope depth keep it part
    full there (the packs' Class600, S, T, Shch and Gato 0.47-0.62, XXIII 0.33, GWX's VIIC/41
    0.74 and Undine 0.77). The packs' VIIF, whose `.sim` surfaced draught is 12 m, takes its
    12 m periscope order as an order to the surface. "Maintain" keeps it as it
    is shallower than the submerged draught and fills it below. The vents let water in at
    the `.sim`'s `ManBT_flood_speed` read as litres a second (the full rate: a VIIC's
    104 long tons in 10.6 s, `SubmarineHandling::flood_time`) times the sea pressure's share at the
    keel, `flood_share(k) = k / (k + 10.3 m)` (`dive::flood_share`: about 1/3 at 5 m, 1/2 at
    12 m, 3/4 at 30 m, 0.9 at 100 m), a crash dive and an ordinary dive at the same rate.
  - *Orders shallower than the hull*: an order at or shallower than the
    submerged draught is dropped once the keel's highest point (the keel depth less 0.4 of
    the length × sin of the pitch, `HULL_HIGH_POINT`) is shallower than the submerged
    draught (`SubmarineParams::at_hull_order`): the depth order no longer steers, the
    planes go to level and the dive tank back to half; the main ballast keeps the order's
    share. A boat spawned surfaced is on the surface order. A boat whose submerged draught
    lies deeper than an order cannot hold it: OAE's and GWX's Class600, S,
    T, Gato and XXIII (submerged draughts 14-25 m) ordered to the default 12 m from the
    surface rest at a keel of 9.3-10.6 m (Class600 10.3 m), the scopes clear; OAE's and
    GWX's VIIF reads a surfaced draught of 12 m (submerged 13 m) and floats at her 12 m
    order.
  - *Ordinary surfacing* (`Depth(0)`, any order shallower than the surfaced draught):
    after `BLOW_DELAY` the main ballast is blown by the diesels' exhaust with the
    screws on the diesels (fully surfaced) and the keel above 10.3 m (`EXHAUST_DEPTH`):
    600 l/s per screw at full over the sea pressure (`EXHAUST_PER_SCREW`,
    `vertical::exhaust_rate`), each screw at the revolutions the telegraph's share `s` of
    the diesels' top speed `V` needs, `r³ = s²(1 + s·V)/(1 + V)` (stock `AheadFull` 0.94,
    `AheadStandard` 0.80, `AheadSlow` 0.40: 0.94, 0.81, 0.42 of the revolutions; nothing at
    stop; a declutched charging diesel's at full; astern *guess*, `vertical_step::exhaust_screws`),
    and by
    compressed air at no more than 12 atm (`ORDINARY_BLOW_PRESSURE`) only with the keel
    shallower than 2.5 × the submerged draught (`AIR_BLOW_LINE`, *guess*), and not while the
    exhaust gives more than 300 kg/s; air blows `100 × (supply − p)/p` kg/s against the sea
    pressure `p = 1 + keel/10.3` atm (`vertical::air_blow_rate`: 700 kg/s near the surface,
    500 at 10 m, 300 at 20 m). Deeper she comes up on the planes and the dive tank. These
    are the only blows: nothing blows faster near the surface, no blower, no draining:
    a stock VIIC blows 640-720 kg/s at
    Stop and 700-770 at Full at keels of 6.4-4.8 m, 0.6-0.7 % of the main ballast a second,
    and is within 0.5 m of her 4.8 m about 100-120 s after floating with full tanks. Once
    the keel's highest point is above the submerged draught the order is dropped and the
    dive tank goes back to half ("Orders shallower than the hull").
  - *Emergency blow* (`Command::BlowBallast`, key `E`): the main ballast is blown
    at the store's full pressure at any depth (about 2 900 kg/s at 60 m from a full store)
    down to 0.9 full when started above it, else until empty (`Row::fast_blow`,
    `EMERGENCY_FAST_SHARE`); then the ordinary blow. The dive tank is only lowered.
  - *Compressed air* (`PhysicsState::air`): the store holds 205 atm
    (`AIR_STORE_PRESSURE`); blowing a share of the main ballast costs that share × about
    22.4 × the sea pressure in atm, the store sized so the whole main ballast blown at
    exactly 80 m takes it from 205 atm to the sea's there (`vertical::air_cost`,
    `air_cost_factor`, `AIR_COST_DEPTH`: about 22 atm at the surface, 44
    at 10 m, 196 at 80 m for the whole main ballast); a blow does
    nothing while the store's pressure is below the sea's. Without the realism option the
    store stays full. The compressor runs whenever she counts as surfaced (snorkel
    included).
  - *Crash dive planes*: the same laws as any depth order, the dive tank
    steering the depth fast (above). A depth order that ends the crash dive reaches the
    planes only after the planes' delay; until then the planesmen go on levelling her off
    for the crash depth (`vertical_step::crash_levelling`, the old target in
    `planes_target`). A crash dive is ignored at `CrashDepth` or below it
    (`vertical::crash_allowed`).
  - *Dive* (the `D` key, `Action::Dive`): an order on down towards the class's `MaxDepth`
    (*data*); the boat does not stop by herself before it (`D` keeps her
    diving to 139 m). Without a `MaxDepth` the ordered depth goes 10 m deeper.
  - *Crash dive in shallow water* (`Tuning::crash_dive_keel`; OAE, stock none): with a
    known floor the crash dive levels off at the sea depth less the minimum (never below
    nothing) when that is shallower than its own level (`physics::crash_target`: 50 m of
    sea and the 4 m minimum give 46 m); when that is shallower than periscope depth the
    order is refused, and the player hears only "We're in shallow waters, sir!" (string
    4409, `CrewRefusal::ShallowCrashDive`;
    checked against the tuning file's own comment and example, which also take off the
    periscope depth). The minimum is OAE's global tuning
    file's `Minimum depth under keel crash dive` (*data*: 4 m) while its switch `Switch
    crash depth correction on or off` is on.
  - *No stern pitch cap* (the planes' places, the whole mass and the pitch
    inertia replace it): the screws' position from the model (`SubmarineParams::screws`,
    `data::model_screws`: the mean of the nodes named for the propellers) only sets their
    immersion. Target: a crash dive reaches at most about 14° bow-down while she sinks
    bodily; the screws never clear the water for seconds; the stern never rears while the
    bow is still on the surface. Stock VIIC from flank: steepest 16.1°, the hub at least
    1.45 m under. Test `real_handling_response_dive_attitude` (all sets; VIIC, IIA, IXC,
    XXI; crash dive and P; from flank and slow).
  - *Periscope depth during a crash dive*: test `real_handling_response_crash_then_periscope`
    (stock VIIC, flank and slow, P 5/10/20/40 s after the crash order, deep water and a
    floor at 25 m): with the six-section hull, deep at flank, steepest 3.3° (P at 5-10 s), 10.7°
    (20 s) and 16.1° (40 s), the screws' hub at least 1.45 m under the calm surface, level at
    periscope depth 35-44 s after P at 5-10 s but 123 s at 20 s (the stock fault;
    the packs 41-49 s) and 142 s at 40 s (the reference P from 58 m was at 13-14 m about
    70 s later; the steepest asserted at 17° at most).
  - *Diesels and motors* (`dive::step_changeover`): a clock runs while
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
    the keel is already at the crash depth); an ordinary dive leaves the telegraph alone.
    **The hull's resistance rises as she goes under** while
    the diesels still push (`step::surge`): each of the six sections
    meets `k·u·(1 + u)` × its share, `k` passing from the surfaced to the submerged value
    as its own keel depth goes from the surfaced to the submerged draught (× the share of
    it in the water); `k = P/((V + 1)·V²)` from the engines' power and top speed, diesels
    surfaced and motors submerged (`vertical::ahead_coefficients`: stock VIIC about 2⅓
    times as much submerged; the `.sim`'s `FR` line × the mass where a plant gives no
    power; with neither, a hull reaching her top speed in about 90 s, *ours*, for
    hand-built boats). **The screws** turn for the plant's own law: the wanted revolutions
    `r` solve `r³ = k·v_o²(1 + v_o)/P` at the ordered speed `v_o` (the throttle × the
    plant's top speed, × the astern share astern), within the damage, battery and boost
    caps; their power `share·P·r³` follows it about a second behind (`SHAFT_TAU`, *reference*), and the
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
    (`tests/it/physics.rs`), the odd cases in `dive.rs`; the reference crash dive from 10 kn
    keeps within 2 kn of its 6 (5.7-6.3 kn at 31-36 s; `observed_crash_dive_and_periscope_depth`).
  - *Screws out of the water* give no push: the thrust (and the screws' wash over the
    rudder and stern planes) is scaled by the share of the blade disc under the water at
    the stern (the model's hub and blade reach, the wave surface and its slope;
    `step::screw_immersion`; test `screws_out_of_the_water_give_no_push`).
  - *The planes' drag* is part of their force ("Planes and the hull's
    motion" in `simulation/depth/planes-and-hull-motion.md`): put over at a VIIC's flank on the motors they take her from 7.6 to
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
    `the_recorded_crash_dive_with_and_without_guns_manned` (the reference 6, 6, 7, 8, 13 m
    within 6.5 m, ours about 5 m behind at 20 s; the same with guns manned).
  - *The packs* (`Tuning::dive_waits_for_transfer`, profile `[TORPEDOES]
    DiveWaitsForTransfer`: OAE and GWX on, stock off): a surfaced boat moving
    torpedoes in from the deck canisters refuses a dive or crash dive
    (`physics::refuse_dives`, `SimEventKind::DiveRefused { unit, seconds, crash }`; the
    watch officer says the packs' "We must wait %2.0f minutes to dive.", the alarm line for
    a crash dive, which gives the started minutes plus one, `game/event-log.md`). Stock dives and pauses the transfer. With the packs' deck rules
    (`Tuning::external_reload`) a crash dive is an alarm that breaks the transfer off and
    waits the crew's securing time instead; work held by the weather has nobody on deck
    and is simply dropped by the dive (`simulation/weapons/torpedo-room.md`, "Stores and
    moves": the "Weather", "Dives" and "The alarm" items).
  - *Crew lines*: P (exactly the boat's `PeriscopeDepth`) is repeated as "Periscope
    depth", any other depth as "New depth N meters!" (`opensh` `speech::depth_order`).
  Measured (test `real_handling_response_dive_sequence`, all three sets; P from the
  surface at Standard; s from the order; the present hull): stock VIIC deck under 18.7,
  fully under 40.7, periscope depth 63.0 at 6.0 kn (target 40-60 s), no overshoot; at
  Flank 59.7 s; stopped 115.1 s; IID 79.3 s, IIA 155.1 s, IXC 80.4 s, XXI 56.7 s; from 50 m
  at Standard 96.2 s, no blow. Earlier figures of the packs (before the six-section hull): OAE
  IID 34.2, IIA 43.4, VIIC 60.7, IXC 56.0 s; GWX IID 30.3, IIA 43.6, VIIC 46.3, IXC 50.9 s.
  P at slow (stock VIIC): under after 25.0 s (target 32.5); sinking per 10 s from the
  order 0.4, 0.7, 0.7, 1.6, 1.5, 0.9 m; within 0.5 m of 12 m after 100 s. Crash dive from flank (stock VIIC, 17 kn): 16.5 kn at 2 s,
  12.3 at 6 s, 9.2 at 10 s, 8.2 at 14 s, 7.7 at 20 s (target: 15 to 8 kn
  in about 15 s). Before the sequence (the motors at the
  order, the planes and tanks as one lagged path, museum flood times): VIIC 43.2 s at
  6.1 kn, stopped never (held at 6.2 m), IIA 59.8 s, IID 38.0 s, IXC 63.1 s, XXI 39.6 s,
  from 50 m 63.4 s.
