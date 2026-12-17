# Game: feeding the renderer, effects, sinking ships and combat

Part of [rendering.md](rendering.md) (how the game feeds the renderer).

- **Effects** (`effects.rs` in `opensh-present`, renderer `effects` API, `rendering/effects/README.md`): built every frame from
  the interpolated poses and the sim events (`EffectsTracker`, owned by the session):
  - wakes: a hull wake (bow wave, stern wake, Kelvin arms; scaled by speed and the unit's
    length and beam from the snapshot, else the model's bounds) for ships and for a boat
    as far as its hull pierces the sea (`piercing_span`: the casing, `0.3 beam` above the
    waterline from stem to stern, and the tower, 14 % of the length round the bridge watch
    up to 0.2 m under the watch's mount (the bulwark's top), posed with pitch and roll against the local
    wave height at 65 points): a diving boat's surface wake and its hull-water footprint
    cover only the part still out, their front retreating aft with the point where the
    casing goes under, the tower's alone once the deck is under
    (`a_diving_boats_wake_starts_where_its_hull_pierces_the_sea`); the wave height over a
    point is that of the displaced surface drawn there (the horizontal displacement
    inverted, as the renderer draws it), at the frame's shown time like the poses. The
    wake's width is the exposed part's breadth (the beam with the casing out, 0.4 beam with
    only the tower) times how far it stands out (full at 1 m), smoothed in time (per boat in the
    tracker, with time constants of a third of the data's fade times of the boat's hull
    strip, `1 / FadeInSpeed` and `1 / FadeOutSpeed`: the Type VIIC rising over 0.5 s,
    falling over 3.3 s; without data 1.5 s and 3 s), and its trail starts when the
    exposure began: a trough baring the tower at periscope depth gives a brief wash of
    the tower's size, never the whole hull's with its old trail lit up
    (`a_trough_baring_the_tower_gives_a_brief_tower_sized_wash`); each wake takes the
    class's strip for its role (`effects::ClassStrips`, read with the unit's mounted
    parts, `opensh_fxdata::wake_strip::read_unit`): the whole hull the hull's strip, the
    tower alone the tower's awash strip, a feather a mast's strip; with nothing out no
    foam trail when the class has wake strips in the data (their height bands end above
    periscope depth: `the_data_strips_leave_no_trail_once_the_boat_is_under`), else (no
    data) a submerged wake down to 25 m (fading with depth), none deeper; a feather for every
    mast whose head is above the surface while the hull is under (a narrow hull wake 2 m
    long, as wide as the mast's own geometry but at least 0.4 m; its stem 0.1 m behind the
    head, nothing ahead of it; `no_foam_ahead_of_the_periscope`,
    `every_raised_scope_leaves_its_own_feather`): both periscopes, each at its drawn head
    raised by its own share, and any other mast of the model (`rendering/effects/wake-wash-and-cost.md`,
    "Mast feathers"); a model without masts (a placeholder) leaves one at the player's
    periscope height over the watch point; torpedo bubble tracks (steam
    torpedoes, class `G7a…`: visible, with the data's surface strip while the torpedo runs
    within its height band, 0 to 100 m; electric: 0.05, nearly invisible), all with trails
    sampled every 5 s of simulation time, and while the unit turns whenever its heading
    has changed by 6° (at most every 0.25 s, `TRAIL_TURN_STEP`: the renderer's trail curve
    keeps the arc of a hard turn or a torpedo's gyro turn); the samples fall on whole
    multiples of 0.25 s of simulation time (`TRAIL_LATTICE`), the position and heading
    interpolated between the two snapshots around each, so a trail does not depend on how
    often snapshots arrive (frame rate, time compression, headless:
    `trails_do_not_depend_on_the_snapshot_rate`), and kept 600 s (newest first,
    at most 128; with ages: the
    renderer derives each point's speed from them, so a speed change lags along the wake;
    each sample is
    moved from the unit's reference point to the wake's own point by the offset turned to
    the sample's heading; a unit that jumps more than 30 m beyond twice its speed since
    the last sample, or a sample from a later time, starts a new trail, so no foam band
    joins an old place to a new one; a stopped unit, a removed one or one no longer
    reported frees its trail; a spent torpedo's trail (hit, ran out, sank) stays as a
    bubble wake with speed 0 at its end point, fading from its oldest end, and is freed
    90 s after the end, `TORPEDO_TRAIL_LIFETIME`, *open value*); the wake foam is the frames a hull wake strip of the data names
    (`LayerAnimation`: `foam01` … `foam12` in `data/Misc`) played in that strip's four
    layers (sizes, frame rates, scroll; `opensh_app::foam::load`, the first hull strip
    among the boats' and then the ships' `.val` files, once per data set, window and
    headless), tinted with the environment's wake colour (`ShipWakeAboveWaterColor`,
    `WaterLook::wake`);
    effects particles stay on (the hull wash of surface hulls is particles);
  - hits: `TorpedoHit` → a big water column at the hit (strength 2.5) and two more 14 m
    fore and aft along the hull (1.5; the ship's last heading), no fireball (the data's
    torpedo explosion, `@ref_torp_great_explosion`, is white water and a white splash with
    no fire of its own; a fire burst at the hit was an orange ball in front of the column)
    *(fitted to the C2 hit observed in the original stock game: a white column over about
    a third of the hull)*; a
    ship lost within 10 s of its hit (a keel break) bursts again at the hit (strength 1.2, `BREAK_FIRE`; was 2.5, an orange ball filling the optic where the observation shows grey smoke)
    and three times more along the hull (14 m aft at 0.8 s, 11 m forward at 1.7 s, 4 m aft
    at 3.2 s; strengths 0.8, 0.6, 0.5; `BREAK_SECONDARIES`) *(our fit to the observation's
    shots 2–10 s after the impact: flash and smoke filled the binocular view, burning
    wreckage thrown out)*;
    `DepthChargeLaunched` → a small splash; `DepthChargeDetonated` (at the charge's
    depth: the simulation places it there, test `a_charge_goes_off_at_its_set_depth_after_sinking_there`)
    → `depth_charge_bursts`: at once an `UnderwaterBlast` at the charge itself, strength 0.5
    (a 290 lb amatol charge against the 280 kg torpedo warhead,
    `notes/history/convoy-escort-practice.md`): flash, gas bubble, rising bubbles, a lit
    patch on the sea over a shallow one; never a fireball. Then on the sea above it,
    lower and later the deeper: a white `Dome` (8 m × e^(−d/25 m) high, after
    0.1 s + d / 150 m/s, none below 90 m), a column above 40 m (6 + 34 × (1 − d/40 m)² m)
    or a boil down to 200 m (6 m → 1.2 m), both after 0.4 s + d / 12 m/s (the gas rising);
    nothing on the sea below 200 m (all *guesses* in the spirit of period films; test
    `a_depth_charge_bursts_at_its_depth_and_the_sea_answers_later`). The column does not rise
    at the surface the moment the charge goes off (that would make charges look as if they burst on the surface). That is OpenSH's
    own look, kept where the data has no effects: with them (`EffectsTracker::set_charge_effects`,
    `opensh_fxdata::charge_bursts`) the charge shows its record's `under_explosion` at its depth at
    once and its `water_explosion` on the sea when the shock arrives (full size down to 40 m,
    0.4 of it at 90 m, none deeper), and a launched charge its `splash` and `bubbles`
    (`rendering/effects/particles.md`, "Effects from the data");
  - bombs: `StoreHit` → an explosion burst (strength 0.25, *guess*);
  - smoke: funnel smoke for ships under way (density from speed, full at 7.7 m/s; from the
    model's funnel outlets, else 0.7 of the height at the centre). Ship fires are the
    sinking pass's (below);
  - burning oil on the sea (`UnitView::burning_oil` and the removed units'
    `Snapshot::removed_oil`, `simulation/fires.md` "Fires"): fire
    emitters (`SmokeKind::Fire`) at the sea surface, one per 15 m of the patch's radius, at
    most three (the centre and seeded points at 0.55 of the radius), each `0.6 × radius / n`
    wide (3–8 m; *our fit* to the observed fire on the water: one tall column) × √intensity
    (the flames shrink as it dies down), density the patch's intensity; the flames burn
    after the ship has gone until the patch begins to die down, 80 s from the spill
    (the patch's `BurningOil::burn`, from the data's burning-oil life), then its black column drifts off
    over 60 s (`oil_out_for`, the tracker remembers each patch until then); the fires light
    the sea and hulls (the renderer's fire light).
  Window: wind from the sea state; headless: the same, built at the final tick (the log
  line "effects: N wakes, N bursts, N smoke sources").
- **Sinking ships** (`sinking.rs` in `opensh-present`, renderer `set_ships`, `rendering/sinking.md` "Sinking ships"):
  `SinkTracker` (owned by the session and by the window's game) records the first damage
  (`Damaged`) and the loss (`Sunk`, or a unit seen dead in a snapshot) of every ship and
  submarine; every frame `ShipsInput` builds a `ShipVisual` for each damaged or sinking one:
  pose from the interpolated body, the hull box from the model bounds (draught from the
  model's bottom; freeboard 6 % of the length, 1–12 m, *guess*), velocity from heading and
  speed, `loss` from `UnitView::loss`, the times since loss and first damage, `break_z`
  where the model's hull halves meet, the fires from the simulation (`UnitView::fires`:
  zone position in model space, raised to the deck (the hull box's freeboard) when the zone
  lies under it, a hold or bunker burning out through the deck; size, intensity; oil fires
  make `oil` 1, else 0.3), a seed
  from the unit id. A wreck at 500 m (`DROP_DEPTH`) or deeper with no fire left is dropped. The model loader
  (`world.rs`) appends the ship's hidden fore/aft hull meshes (`opensh_fxdata::sinking::
  load_halves`) to the importer and tags every node: whole hull, a half, or a part by its
  Z. Afloat, the halves stay hidden; broken (`ShipVisual::is_broken`), the whole hull hides,
  the halves are drawn at `half_poses`, every other part at `part_pose(z)`, and the
  propellers stop. Debris (`ShipVisual::debris`: one piece per 10 m of hull length, let go where the waterline crosses it, only for classes with a sinking entry: `rendering/sinking.md` "Debris") uses the data's
  debris models (`opensh_fxdata::sinking::debris_models`, uploaded at the first ship) lifted
  onto the waves. The data's smoke, flame and bubble sprites are set once
  (`opensh_fxdata::sinking::data_sprites`). The headless log prints "ships: N damaged or
  sinking (N broken), N debris pieces".
- **Gunfire and air combat** (`combat.rs` in `opensh-present`, renderer `set_combat`, `rendering/gunfire.md` "Gunfire
  and air combat"): the snapshot has no guns or aircraft state, so the sim thread (and the
  headless session) also publishes a `CombatView` (`Published::combat`, captured from the
  `SimState` with the batch): the player's gun stations (`guns::station_views`), deck
  clearing, shells in flight (shooter, origin, end, fire and impact times, calibre parsed
  from the gun's name, else 0.1 m surface / 0.02 m AA; one AA round in three a tracer),
  stores falling (`air.stores_in_air`), the aircraft views and every unit's gun mounts
  with their targets (`mount_targets`: the gun models train on them, `rendering/moving-parts.md` "Gun
  mounts"). `CombatTracker` turns events
  into timed effects: `GunFired` → muzzle flash aimed at the target; `ShellBurst` → splash
  or flak burst; `ShellHit` → hit flash; `AircraftDestroyed` → the aircraft trails smoke
  (also any aircraft below 60 % health); `AircraftCrashed` → crash splash. Each is kept for
  its renderer life constant (`FLASH_LIFE`, `SPLASH_LIFE`, `FLAK_LIFE`, `HIT_LIFE`,
  `CRASH_LIFE`), a burst with a data effect for that effect's duration
  (`CombatTracker::set_data_effects`: the guns' fire by bore on the flashes, the shells'
  `splash` and `explosion` by bore on splashes and hits; `effects::use_data_effects` hands the
  set read at load to both trackers); store sizes are *guesses* (bomb 1.4 × 0.3 m, depth charge 1.3 × 0.45 m).
  The headless log prints "combat: N flashes, N shells, …".
- **Star shells and hedgehogs** (`combat.rs`, through the same combat frame): each burning
  star shell (`CombatView::flares` from `asw.flares()`) is a muzzle flash kept at its first
  instant (bore 0.3 m: the light's size, *our choice*) and a small burning trail, hanging
  from about 350 m down to 50 m at 5 m/s as it burns out (*guess*); the sea and hulls
  round it get a warm ambient light, the simulation's illumination there × 0.12
  (`light_by_flares`, *tuned on screenshots*). A `HedgehogFired` salvo makes a ring of
  small splashes (bore 0.18 m) where its bombs went in, spread over 1.5 s; the bombs
  sinking (`DepthChargeView.contact`) are drawn by the world with their model, as
  1.2 × 0.18 m streaks (*historical*) only where it has none; the depth-charge drums by
  the world.
