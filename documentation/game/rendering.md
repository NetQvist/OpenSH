# Game: rendering

## Rendering

- **One frame-assembly path** (`window/scene.rs`, `Scene3d`): the window's frame
  (`window/frame.rs`) and the headless still (`headless.rs`, `--screenshot`) build the 3D
  frame with the same calls (`advance`, `lay_guns`, `build`, `update_event_cam`,
  `set_view_filters`, `compose`), so a still shows what the game shows. The still runs
  them once with a fixed clock: the frame at the simulation's final time, no wall time
  (guns laid at once, lens drops and propellers run from the mission's start), every model,
  land site and weapon and the land around the eye loaded before the frame (the window
  streams them), its sea evaluated synchronously and held by `SeaWorker::fixed`, the
  session's effects, sinking ships, hull marks and gunfire moved into the scene. Only the
  HUD differs: the still draws the original HUD once (`HudShot`) or the text HUD
  (`--overlay-hud`); the window keeps its HUD layer. `--flash-age` (`Scene3d::flash_age`)
  is the still's one extra input. The still logs what each part holds
  (`Scene3d::log_parts`).
- **Models** (`world.rs`): each distinct unit model (`UnitView::model`) is assembled once with
  `opensh_assets::load_unit` (equipment for the mission date; an AI unit whose `CfgDate`
  differs, `UnitView::fit_date`, in a slot of its own per date, `world::date_key`, so its
  guns and gear are drawn as the simulation fits them) and uploaded; every live
  unit is one set of instances at its pose. A unit whose model fails to load is drawn as a
  magenta box. Sunk units keep being drawn at the pose the simulation gives them (they go
  under).
- **Weapon models** (`world/weapons.rs`, `notes/content/units/weapon-models.md`): a running
  torpedo is its class's root node of the torpedo library (`UnitView::model`, the root
  whose designation is `UnitView::class`), cut out with its origin at the root, at the
  torpedo's pose (heading, pitch); its two screws (`…_propeller01`/`02`) counter-rotate
  about the body's axis (model Z through the model's bounds centre across: the screw
  nodes' origins lie off the shaft) at speed in knots × 34 rpm (*guess*, about 1,500 rpm
  at 44 kn). Charges and stores outside the unit table (`world::weapon_poses`: the
  snapshot's `depth_charges`, the combat view's falling stores) are drawn with the library
  root of their name (`DepthChargeView::name`, `StoreView::name`): hedgehog bombs and
  aircraft bombs and depth charges nose (model −Z) along their velocity; a depth charge
  whose root has no geometry (every set's) as the drum the stern rack rolls off (the
  `DCRack_BarrelFall` node, its origin at its centre) in the rack's attitude. Models load
  on first sight: during a mission on the model loader's worker thread (`world::loader`;
  `World::stream`, `World::stream_weapons`), the main thread putting one finished model per
  frame on the GPU, the unit, torpedo or charge not drawn until then (and a store
  without its model drawn as no streak either); on the loading screen on worker threads,
  uploaded in the units' order (`World::start_batch`, `World::step_batch`;
  `game/loading.md`); in headless stills on the calling thread (`World::prepare`,
  `World::prepare_weapons`). A unit
  resolves its model slot once (`World::resolve`), so the frame builds no model keys. A
  load failure is logged once and leaves the placeholder: a 7 m grey box for a torpedo, a small dark box for a
  drum, the combat pass's streak for a bomb (`CombatInput::modelled` says which stores
  the world draws).
- **Debug markers** (`world.rs`, off by default; Shift+F12 or `--markers`): an orange pole
  (0.6 m × 5 m) over a running torpedo and a yellow pole (1.5 m × 10 m) over a live
  submarine deeper than 4 m, standing on the waves. They are a testing aid only: what the
  player sees of a torpedo is its bubble track, of a dived boat its periscope feather
  (Effects). Dragging the external camera below the surface shows the units themselves,
  against the underside of the sea drawn as flat dark water (no underwater rendering yet).
  Depth charges sinking are drawn with their models (above).
- **Propellers** (`world.rs`, `propeller_axes`, `PropellerPhases`): the drawn nodes whose
  name (trimmed, lower case, spaces as `_`) contains `propeller` (not the `aud_` sound
  anchors; a bracket node such as `sup_propeller…` that holds a propeller node is skipped)
  turn about their own shaft: through the node's origin (the hub; the node's geometry
  includes the shaft, so its bounds centre lies metres forward of the hub) along the
  node's Z axis (the stock shafts are toed out about 3°, ships' nodes point the other
  way: the axis is taken pointing aft). Angle += rpm/60 · 2π · seconds of simulation time
  shown, rpm = the simulation's shaft revolutions `UnitView::shaft_rpm` (signed: the
  engine throttle, which follows the telegraph or ordered speed at the machinery's rate, ×
  the rated `eng_rpm` of the plant driving now: `.sim` `Propulsion` for ships and boats on
  the diesels, `E_propulsion` on the motors; where the data has no `eng_rpm`, the plant's
  flank speed in knots × 28 for submarines, × 8 for ships, *our choice*). So the screws
  spin up and down with the engines rather than the hull's speed, stand at all stop while
  the hull glides on, and reverse astern; a lost unit's stand. Every screw of a unit turns
  at the one shaft rate (the data gives one plant per unit), and a port screw (name
  ending `_l`, also `PROPELLER L`) turns the other way. `tests/it/real_propellers.rs` checks
  hubs, axes and radii of the stock models. Torpedo screws: see Weapon models.
- **Hulls in the water** (`EffectsTracker` → `Renderer::set_hull_water`, `rendering/hulls-in-water.md`
  "Hulls in the water"): every live ship and every boat less than 15 m down deforms the
  sea round it; the tracker smooths each boat's vertical speed and times its deck (0.3 ×
  beam above the reference point, *our choice*) crossing the sea level, so surfacing and
  diving show water draining off or closing over the hull.
- **Propeller wash** (`World::screws` → `Renderer::set_screws`, `rendering/propeller-wash.md`): every
  turning screw of a live ship or boat within 1.5 km of the camera's origin (not of a ship
  broken in two): hub and thrust axis in the render frame, radius from the node, the
  unit's velocity, signed rpm as above and a load of 0.3, raised towards 1 by
  acceleration (0.15 m/s² = 1) and falling back over about 4 s (*our choices*). The phase is per unit
  and integrated over the shown time, so it stops when paused and speeds up with time
  compression. Aircraft: nodes named `…helix…` turn at 22 turns per second (*guess*) while
  the aircraft is alive (port engines, `_L0…`, the other way); the data's drawn blur quads
  (`fake_helix…`) stay as they are, and each propeller also gets a renderer `PropDisc`
  (hub, shaft axis, radius from the node's bounds).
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
    parts, `opensh_app::wake_strip::read_unit`): the whole hull the hull's strip, the
    tower alone the tower's awash strip, a feather a mast's strip; with nothing out no
    foam trail when the class has wake strips in the data (their height bands end above
    periscope depth: `the_data_strips_leave_no_trail_once_the_boat_is_under`), else (no
    data) a submerged wake down to 25 m (fading with depth), none deeper; a feather for every
    mast whose head is above the surface while the hull is under (a narrow hull wake 2 m
    long, as wide as the mast's own geometry but at least 0.4 m; its stem 0.1 m behind the
    head, nothing ahead of it; `no_foam_ahead_of_the_periscope`,
    `every_raised_scope_leaves_its_own_feather`): both periscopes, each at its drawn head
    raised by its own share, and any other mast of the model (`documentation/rendering/effects/wakes.md`,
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
    `opensh_app::charge_bursts`) the charge shows its record's `under_explosion` at its depth at
    once and its `water_explosion` on the sea when the shock arrives (full size down to 40 m,
    0.4 of it at 90 m, none deeper), and a launched charge its `splash` and `bubbles`
    (`rendering/effects/particles.md`, "Effects from the data");
  - bombs: `StoreHit` → an explosion burst (strength 0.25, *guess*);
  - smoke: funnel smoke for ships under way (density from speed, full at 7.7 m/s; from the
    model's funnel outlets, else 0.7 of the height at the centre). Ship fires are the
    sinking pass's (below);
  - burning oil on the sea (`UnitView::burning_oil`, `simulation/fires.md` "Fires"): fire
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
  from the unit id. A wreck deeper than 100 m with no fire left is dropped. The model loader
  (`world.rs`) appends the ship's hidden fore/aft hull meshes (`opensh_app::sinking::
  load_halves`) to the importer and tags every node: whole hull, a half, or a part by its
  Z. Afloat, the halves stay hidden; broken (`ShipVisual::is_broken`), the whole hull hides,
  the halves are drawn at `half_poses`, every other part at `part_pose(z)`, and the
  propellers stop. Debris (`ShipVisual::debris`, 48 pieces per damaged or lost ship, `DEBRIS_PIECES`) uses the data's
  debris models (`opensh_app::sinking::debris_models`, uploaded at the first ship) lifted
  onto the waves. The data's smoke, flame and bubble sprites are set once
  (`opensh_app::sinking::data_sprites`). The headless log prints "ships: N damaged or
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
- **Frame**: the mission frame has the engine axes, so a pose becomes `translate(position −
  origin) · Ry(−heading) · Rx(pitch) · Rz(−roll)` (bow = −Z, ADR 0011). The subtraction is
  done in `f64` against the camera's origin (orbit target or eye) before converting to
  `f32` (ADR 0013).
- **Sea** (`sea.rs`): the renderer's ocean pass (`rendering/ocean.md`, "Ocean") fed with wave grids
  from `opensh-ocean` (`ocean.md`, ADR 0015).
  - Sea state: a fully developed wind sea, `U₁₀` = the mission's `WindSpeed` (m/s),
    direction from `WindHeading`. Whether that heading is where the wind comes from or goes
    to is not known (ADR 0015); we take it as the direction of travel, the wave model's
    convention (`wind_direction`), until an observation settles it. The built-in slice
    scenario sets no weather; the game gives it 5 m/s (the mission editor's default)
    blowing south (`sea::scenario_weather`) until the slice carries its own. `--wind`
    overrides the speed. Seed: the simulation's seed. The field is rebuilt
    (`WaveField::set_sea_state`, same random numbers) when the requested sea state changes;
    today the weather is fixed for a mission.
  - Time: the display clock's simulation time (`interp.rs`), so waves move at the time
    compression's rate.
  - Window: a worker thread (`SeaWorker`, thread "sea") runs `evaluate_into` with half the
    cores (1–8; the result does not depend on it). `SeaWorker::present` asks for grids
    ahead of the shown time (`SeaPacer`: 3 mean or 2.2 worst recent turnarounds ahead,
    request times at least a fifth of that apart) and each frame blends the two finished
    sets around the shown time (`blend_grids`, per texel, about 1 ms), so the sea is at the
    exact shown time every frame; only a worker later than the lead holds the nearest set.
    At most 8 sets are held; buffers are recycled. Before the first frame the window waits
    up to 5 s for the first grids. The viewer keeps `SeaWorker::update` (newest grids).
  - Headless: `sea::evaluate` synchronously at the exact final tick, so screenshots are
    deterministic; the scene shows it through `SeaWorker::fixed` (no thread, nothing
    asked for), scaled by position as the snapshot says.
  - Every frame `Renderer::set_ocean` gets the grids with `origin` = the render frame's
    mission-frame `(x, z)` origin in `f64` and `sea_level = −origin.y` (ADR 0013, 0014; the
    mission frame's `(x, z)` stand in for world coordinates). It is skipped when grids and
    origin are both unchanged.
  - Wave motion of units: the simulation's heave, pitch and roll in the snapshot poses
    (`simulation/sea.md`, "Sea"; the same field, seed and time as the drawn sea), none for
    a dived boat. The first-person eyes ride with the hull and the view tilts with 0.6 of
    its pitch and roll (`view::HULL_TILT_SHARE`, *guess*): the horizon rocks on the bridge.
    `UnitView::heave` keeps the wave share of `position.y`, so the hull-in-water effects
    read the calm-water deck.
  - Cost (release, RTX 4090 desktop, 16 threads, default 3 × 256² cascades; window run
    600 frames): FFT 6.8 ms average on the worker thread, `set_ocean` (mips, foam quantile,
    upload) 1.9 ms per frame on the render thread. Headless: 40–120 ms for the field plus
    one evaluation.
- **Sun and sky** (`sky.rs`): `opensh_core::astro::sky_state` for the mission start in UTC
  (a mission file's time is its zone's local clock, `MissionInfo::julian_at`) plus
  the elapsed time at the mission origin's latitude/longitude, turned into
  `Lighting::daylight` with the outdoor fill light (`OUTDOOR_FILL`) and the objects' share of the sun (`object_sun`, `rendering/lighting.md`, "Fill light"); recomputed every 10 simulated seconds, with the night sky
  (`NightSky`: the moon's direction, the stars turned by the local sidereal time). Auto-exposure as the renderer
  sets it (headless frames snap, window frames adapt). The simulation computes its own
  sensor daylight from the same `sky_state` (`simulation/sensors.md`, "Daylight"): the game passes
  no light to it, the mission loader sets the clock.
- **Weather** (`sky.rs`, `MissionSky`; renderer: `rendering/weather.md`, "Weather and night"): the
  mission's `Fog`, `Clouds`, `Precip` and wind through `Weather::from_mission`, with the
  sea region at the mission origin (`SeaRegions`) as the sea type and the mission month
  (snow in the Arctic outside summer). Fixed for the mission (the random weather changes are
  not simulated yet). Every frame `set_weather` gets the shown simulation time (rain,
  cloud drift) and the world position of the render origin (clouds stay put), and
  `set_night_sky` the night sky. The data's cloud textures are set once per renderer
  (`opensh_app::clouds`), and the data set's cloud banks once (`opensh_app::sky_banks`,
  `documentation/rendering/sky-banks.md`; GWX only). The headless log prints the weather (cover, deck, visibility).
- **Land and harbours** (`land.rs`; `world.md`, "Using the terrain in a frame"): the world
  data of a data set (`LandData`: terrain database, land cover, harbour locations by
  area) is opened once (window: at the first mission start). Per mission `Land` sets the
  ground textures of the mission date (`opensh_app::coast::terrain_look`), runs a
  `TerrainStream` (`opensh_app::coast`: `TerrainStreamer` on half the cores, 1–8) with a
  120 km range around the camera's world position (mission-frame point + the world position
  of the mission origin), and gives the renderer the draw list each frame.
  - Upload cap while playing: at most 16 tiles or 3 ms per frame (`UploadCap::FRAME`); tiles
    waiting for upload are drawn as their nearest uploaded ancestor, so the coast has no
    holes. Tiles that stay below −40 m are kept off the GPU while the eye is above the sea
    and uploaded when it dives.
  - Harbours: the map is cut into 60 km squares; every location with a placement file
    belongs to the square of its position. Squares within 30 km of the eye are built on
    the "harbours" worker thread (`opensh_app::harbour::HarbourKit`: library index and
    library files kept between builds; heights from `TerrainGround`, the tiles' own rule)
    into one scene each; the worker also prepares its upload (`SceneUpload::prepare`: mip
    chains, vertices), and the render thread creates the GPU resources a slice per frame
    (`Renderer::step_scene_upload`, 1.5 ms budget while playing, unlimited when loading;
    one area at a time); the finished scene is drawn as instances relative to the frame's
    origin; squares beyond 45 km are released (an upload under way is cancelled).
  - Loading: the loading screen waits (at most 30 s) until the terrain around the start is
    built and uploaded and the harbour squares near it are uploaded; headless stills wait
    for all of it (at most 120 s). `--no-land` turns it off.
- **Unit models stream by range** (`World::set_focus`, `MODEL_LOAD_RANGE` 30 km,
  `MODEL_KEEP_RANGE` 40 km): the window loads a unit's model (and the loading screen waits)
  only when it is within 30 km of the camera (after the loading screen on the model
  loader, above), and releases a model with no unit within 40 km
  (its hull shape stays for the simulation). Headless stills load every model. Budget and
  caches: `documentation/architecture.md` "Memory".
  - Cost (release, RTX 4090, 16 threads, 1920 × 1080, MSAA 4×): a harbour
    start (Lorient, campaign `--at 47.735N,3.355W`) loads in 0.5–0.7 s (about 300 tiles,
    0.6–0.9 ms each on the workers; one harbour square of 4,241 instances built in
    0.3–0.4 s on the worker, uploaded in 125–150 ms). Headless frame plus readback:
    4.0–5.0 ms with the land (≈ 94 terrain tiles, 0.82 M terrain triangles, 4,300
    instances) against 3.0 ms without; open sea 2.9 ms either way. Window (vsync-bound
    120 Hz display, 600 frames): median 8.3 ms with the land, without it and on the open
    sea alike. Moving into a new harbour square cost one frame of about 150–200 ms on the
    render thread with the one-shot upload; with the budgeted upload the slowest land
    update is 11–60 ms (`real_land`, the step that completes the upload). The window prints the frame times on exit (mean,
    median, 95th percentile, worst).

- **Cameras** (`view.rs`):
  - external: orbit around the focused unit (default the player's boat), mouse drag and
    wheel; `,`/`.` cycle the focus through all units; on another unit than the own boat
    the orbit's centre stays at least 2 m above the sea (`SUNK_FOCUS_HEIGHT`, *our
    choice*): a sinking ship's camera stays over the place she went down, with her
    debris, slick and smoke, instead of following the hull into the dark (the own boat is
    followed under water);
  - bridge: eye 5 m above the boat's reference point (at sea level when surfaced), looking
    along the bow plus the view offset (drag to look around), `Tab` or `B` binoculars;
  - attack (F3) and observation (`O`) periscope: at the drawn head of that periscope on the
    boat's model (`World::mast_head`, its x/z on the tower and its height, riding with the
    hull's heading, pitch and roll; `View::periscope_eye`, every frame), which rises and
    falls with its mast; the same height above the reference point as the simulation's
    `PeriscopeView::head_above_reference` (`session::periscope_camera_height`, the camera
    straight above the reference point for a model without that mast). Under water when
    lowered or deeper (the camera then sits under the sea level: the under-water look,
    "Under water" in `rendering/under-water.md`). The scope's own tube stays below the eye and out of
    its view (VIIC stock, OAE, GWX, fore and aft); the own boat is
    drawn (its deck, bow, stern and wake when looking fore or aft, as in the original); UZO (`U`): the bridge eye (below), own boat drawn (hidden
    only for a model without a UZO mount, whose eye would sit inside the tower). Optics, fields and zoom levels: "Periscope and TDC".
  - deck gun (F10) and flak (F11): first person at the gun's camera dummy (below);
    `Tab` or the wheel step the zoom. The eye rides with the boat's pose (the view tilts with part of it, above)
    and with the gun: the gun looked from trains and elevates to the view (at its own
    speed and limits) and its camera dummy moves with it (`rendering/moving-parts.md`, "Gun mounts").
  - eyes from the boat's model (`HullShape::of`, `station_eye.rs` in `opensh-present`, `View::set_eyes`): the
    bridge eye at the conning-deck dummy (`Dummy_…conning_deck…`; of two, as on the type II
    hulls whose own dummy sits on the deck under the tower's, the higher), with the UZO
    straight ahead as in the original's stock bridge view and the watch officer's "turn to
    the captain" clip facing it (`notes/content/presentation/interior-and-crew.md`, "Bridge
    watch"), else 1.6 m
    above the watch mount point (`DMY_…Watch…`); the deck gun at its `DMY_…Deck_Gun…_Camera`
    and, zoomed, its `…_ZoomCamera` dummy (a plain `DMY_Camera` / `DMY_ZoomCamera` counts
    for the gun above it, as on GWX's deck gun); each flak gun at its `DMY_…Flak…_Camera` dummy
    (looking along the dummy's axis: on the type VIIC aft over the wake), its position
    (main, `A01`, `A02`, title strings 3709–3711) from the `cfg#…` node above it; the UZO eye 0.1 m above the top of the
    model's UZO geometry (nodes named `…uzo…`) and 0.3 m aft of it, else 1 m above the
    `DMY_UZO` mount. Both rotate with the boat's pose, so the own bow is in view. Without
    a model the fixed heights above apply. Offsets are our estimates. A gun's camera dummy
    stands where the gun's `.cam` places it (`EditObjPos` with `UseInitialLocalPos`, read
    when the gun is mounted, `opensh_assets::unit`): the stock 2 cm guns' eye at the ring
    sight, 0.25 m higher and 0.7 m nearer the shield than the dummy is modelled, so the
    barrel runs away from the eye on its left, as in the original (the 3.7 cm and quad
    eyes move by a centimetre; the deck gun's eye stays as modelled, the 10.5 cm sight's
    moves).
  - station cameras (`station_eye::read_cameras`, `data/Library/Cameras.dat`, the camera
    nodes `_Dummy_Cam_ConningDeck`, `_DeckGun`, `_DeckGunZoom`, `_AA20mmPortGun`,
    `_AA37mmGun`): `CameraParams.AngularAngle` is the horizontal field at 4:3 (stock 75°;
    OAE 69°, GWX 72°; Hor+ from the vertical field that gives; unlike the rooms, whose 75°
    is the vertical field: the original's unzoomed bridge and deck gun frames match this
    reading, `notes/observed/ui/stations.md`), `Optical.ZoomLevels` the zoom steps (stock deck gun 1/2/4, 20 mm
    1/2), `RestrictedRotation`/`AxisRotation` the look-up/down limits (stock deck gun
    −10..70°, bridge −30..90°), `CameraParams.Clip` the near plane. The deck gun's zoom
    steps: 1× at the gun camera, then the sight camera's steps above 1× with the page's
    sight frame (our reading; the 1× observed in the original stock game, has no frame).
