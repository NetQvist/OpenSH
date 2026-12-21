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
  HUD differs: the still draws the station HUD once (`HudShot`) or the text HUD
  (`--overlay-hud`); the window keeps its HUD layer. `--flash-age` (`Scene3d::flash_age`)
  is the still's one extra input. The still logs what each part holds
  (`Scene3d::log_parts`).
- **Models** (`world.rs`): each distinct unit model (`UnitView::model`) is assembled once with
  `opensh_assets::load_unit` (equipment for the mission date; an AI unit fitted for another
  date, `UnitView::fit_date`, whose equipment then differs, in a slot per fit: the units
  whose dates lie between the same two changes of the `.eqp` share one,
  `unit::equipment_days`, `world::fit_day`; so its guns and gear are drawn as the simulation
  fits them) and uploaded; every live
  unit is one set of instances at its pose. A unit whose model fails to load is drawn as a
  magenta box. Sunk units keep being drawn at the pose the simulation gives them (they go
  under).
- **Weapon models** (`world/weapons.rs`): a running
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
  shown, capped at 0.75 rad per 20 Hz step of that time (`BLADE_STEP_CAP`, *reference*), so no
  shaft is drawn faster than about 143 rpm, rpm = the simulation's shaft
  revolutions `UnitView::shaft_rpm` (signed: the engine throttle, which follows the
  telegraph or ordered speed at the machinery's rate, through the rated `eng_rpm` of the
  plant driving now, a second behind: `.sim` `Propulsion` for ships (by the revolutions law,
  `simulation/physics.md` "Shaft speed (ships)") and boats on the diesels, `E_propulsion`
  on the motors; where the data has no `eng_rpm`, the plant's flank speed in knots × 28 for
  submarines, × 8 for ships, *our choice*). So the screws spin up and down with the engines
  rather than the hull's speed, stand at all stop while the hull glides on, and reverse
  astern; a lost ship's run down, a lost boat's stand. Every screw of a unit turns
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

- **Frame**: the mission frame has the engine axes, so a pose becomes `translate(position −
  origin) · Ry(−heading) · Rx(pitch) · Rz(−roll)` (bow = −Z). The subtraction is
  done in `f64` against the camera's origin (orbit target or eye) before converting to
  `f32`.
- **Sea** (`sea.rs`): the renderer's ocean pass (`rendering/ocean/README.md`, "Ocean") fed with wave grids
  from `opensh-ocean` (`ocean.md`).
  - Sea state: a fully developed wind sea, `U₁₀` = the mission's `WindSpeed` (m/s),
    direction from `WindHeading`. Whether that heading is where the wind comes from or goes
    to is not known; we take it as the direction of travel, the wave model's
    convention (`wind_direction`), until it is checked in play. The built-in slice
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
    mission-frame `(x, z)` origin in `f64` and `sea_level = −origin.y` (the
    mission frame's `(x, z)` stand in for world coordinates). It is skipped when grids and
    origin are both unchanged.
  - Wave motion of units: the simulation's heave, pitch and roll in the snapshot poses
    (`simulation/sea.md`, "Sea"; the same field, seed and time as the drawn sea), none for
    a dived boat. The first-person eyes ride with the hull and the view tilts with its
    pitch and roll, swung by the camera's pendulums ("Cameras", below): the horizon rocks
    on the bridge.
    `UnitView::heave` keeps the wave share of `position.y` and `wave_pitch` and
    `wave_roll` that of the pitch and roll, so the hull-in-water effects read the
    calm-water deck along the whole hull.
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
  sensor daylight from the same `sky_state` (`simulation/sensors-light-weather.md`, "Daylight"): the game passes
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
    origin; squares beyond 45 km are released (an upload under way is cancelled). The
    pieces' morphing parts (figures, flags, birds) keep one mesh per library part and
    area, bound to their file's morph on upload and looped on game time while within
    2.5 km of the render origin (`Land::pose_morphs`; `rendering/animation.md`, "Vertex
    morphs").
  - Forests (`land/forests.rs`, `rendering/forests.md`): the patches of the mission day's
    terrain types stamped in 2 km blocks within the trees' 10 km range on a "forests"
    worker thread; the tree kit uploaded once a slice per frame; the trees drawn as
    instances with the harbours.
  - Loading: the loading screen waits (at most 30 s) until the terrain around the start is
    built and uploaded and the harbour squares and forest blocks near it are uploaded; headless stills wait
    for all of it (at most 120 s). `--no-land` turns it off.
- **Unit models stream by range** (`World::set_focus`, `MODEL_LOAD_RANGE` 30 km,
  `MODEL_KEEP_RANGE` 40 km): the window loads a unit's model (and the loading screen waits)
  only when it is within 30 km of the camera (after the loading screen on the model
  loader, above), and releases a model with no unit within 40 km
  (its hull shape stays for the simulation). Headless stills load every model. Budget and
  caches: `game/memory.md`.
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
    wheel; `,`/`.` cycle the focus through the own boat and the units the player's own sensors hold
    (`game/controls.md`); on another unit than the own boat
    the orbit's centre stays at least 2 m above the sea (`SUNK_FOCUS_HEIGHT`, *our
    choice*): a sinking ship's camera stays over the place she went down, with her
    debris, slick and smoke, instead of following the hull into the dark (the own boat is
    followed under water). In Graphics, "Underwater visibility" optionally brightens
    dark water once this camera is submerged. See `game/settings.md` and
    `rendering/under-water/exposure-and-tint.md`.
  - bridge: eye from the model (below), falling back to 5 m above the boat's reference
    point. Look along the bow plus the view offset (drag to look around), `Tab` or `B` binoculars;
  - attack (F3) and observation (`O`) periscope: at the drawn head of that periscope on the
    boat's model (`World::mast_head`, its x/z on the tower and its height, riding with the
    hull's heading, pitch and roll; `View::periscope_eye`, every frame), which rises and
    falls with its mast; the same height above the reference point as the simulation's
    `PeriscopeView::head_above_reference` (`session::periscope_camera_height`, the camera
    straight above the reference point for a model without that mast). Under water when
    lowered or deeper (the camera then sits under the sea level: the under-water look,
    "Under water" in `rendering/under-water/water-volume.md`). The scope's own tube stays below the eye and out of
    its view (VIIC stock, OAE, GWX, fore and aft); the own boat is
    drawn (its deck, bow, stern and wake when looking fore or aft); UZO (`U`): the bridge eye (below), own boat drawn (hidden
    only for a model without a UZO mount, whose eye would sit inside the tower). Optics, fields and zoom levels: "Periscope and TDC".
  - deck gun (F10) and flak (F11): first person at the gun's camera dummy (below);
    `Tab` or the wheel step the zoom. The eye rides with the boat's pose (the view tilts with it, below)
    and with the gun: the gun looked from trains and elevates to the view (at its own
    speed and limits) and its camera dummy moves with it (`rendering/moving-parts.md`, "Gun mounts").
  - eyes from the boat's model (`HullShape::of`, `station_eye.rs` in `opensh-present`, `View::set_eyes`): the
    bridge eye at the conning-deck dummy (`Dummy_…conning_deck…`; of two, as on the type II
    hulls whose own dummy sits on the deck under the tower's, the higher), with the UZO
    straight ahead as in the stock bridge view and the watch officer's "turn to
    the captain" clip facing it, else 1.6 m
    above the watch mount point (`DMY_…Watch…`); the deck gun at its `DMY_…Deck_Gun…_Camera`
    and, zoomed, its `…_ZoomCamera` dummy (a plain `DMY_Camera` / `DMY_ZoomCamera` counts
    for the gun above it, as on GWX's deck gun); each flak gun at its `DMY_…Flak…_Camera` dummy
    (looking along the dummy's axis: on the type VIIC aft over the wake), its position
    (main, `A01`, `A02`, title strings 3709–3711) from the `cfg#…` node above it; the UZO eye 0.1 m above the top of the
    model's UZO geometry (nodes named `…uzo…`) and 0.3 m aft of it, else 1 m above the
    `DMY_UZO` mount. Both rotate with the boat's pose, so the own bow is in view. Without
    a model the fixed heights above apply. Offsets are our estimates.
    In the plain bridge view the model eye rises along the boat's up axis as the
    player turns, from zero ahead to 0.11 m at 45° to either side and beyond
    (`view::frame::BRIDGE_RISE`, smooth step, *our fit*). This clears the lookout's
    cap without moving the watch. Binoculars and UZO keep their mounted eye points.
    A gun's camera dummy
    stands where the gun's `.cam` places it (`EditObjPos` with `UseInitialLocalPos`, read
    when the gun is mounted, `opensh_assets::unit`): the stock 2 cm guns' eye at the ring
    sight, 0.25 m higher and 0.7 m nearer the shield than the dummy is modelled, so the
    barrel runs away from the eye on its left (the 3.7 cm and quad
    eyes move by a centimetre; the deck gun's eye stays as modelled, the 10.5 cm sight's
    moves).
  - station cameras (`station_eye::read_cameras`, `data/Library/Cameras.dat`, the camera
    nodes `_Dummy_Cam_ConningDeck`, `_DeckGun`, `_DeckGunZoom`, `_AA20mmPortGun`,
    `_AA37mmGun`): `CameraParams.AngularAngle` is the horizontal field at 4:3 (stock 75°;
    OAE 69°, GWX 72°; Hor+ from the vertical field that gives; unlike the rooms, whose 75°
    is the vertical field: the stock unzoomed bridge and deck gun frames match this
    reading), `Optical.ZoomLevels` the zoom steps (stock deck gun 1/2/4, 20 mm
    1/2), `RestrictedRotation`/`AxisRotation` the look-up/down limits (stock deck gun
    −10..70°, bridge −30..90°), `CameraParams.Clip` the near plane. The deck gun's zoom
    steps: 1× at the gun camera, then the sight camera's steps above 1× with the page's
    sight frame (our reading; the 1× has no frame).
  - sway and jolts (`station_eye::{CameraSway, SwayState}`, `View::advance_sway`,
    `View::on_events`, `View::hull_turn`): a first-person view turns with the hull's
    pitch and roll, then by its camera chain's pendulums about the hull's axes (pitch and
    roll only, no yaw). Both pendulums are read from the chain (*data*: `CElasticPendulum`
    `Elasticity`, `Dumper`, `MaxAngle`, and `Coef`); the spring is `Elasticity` × 9.81, the
    damping 2√spring × `Dumper`, steps of at most 1/30 s, each angle held at ±`MaxAngle`
    (*reference*). The mechanical pendulum (`MechShocksPendulum`) hangs along the up axis
    plus the mount's motion over g, capped at length 1 (*reference*; the motion taken as
    the mount's acceleration from its last three places, *our reading*), so it swings
    against the hull's tilt; collisions push it by `min(max(0.1/d, 1) × strength, 7)` and
    hits above an energy of 10,000 by `min(energy × 1e-5, 7)` (*reference*). The shock pendulum (`ShocksCollision`) is pushed by every
    near blast and collision by `min(impact × Coef × 0.2, 50)`, away from where it came
    from (*reference*). A push adds push × 1/30 rad/s to the swing (*our reading*). In the
    three sets' libraries the mechanical pendulum sits only on the room cameras (fore,
    aft, radio room, conning tower, its periscope station; OAE and GWX also the free
    command room camera); the bridge, UZO, binocular and periscope chains carry none, so
    those views ride rigidly with the hull (`RotSpring` on the bridge chain is not read).
    In the rooms (`interior::Interiors`) the shown eye's chain is read by its library name
    (`station_eye::room_sway`): with a mechanical pendulum the room camera rides the hull
    rigidly and hangs from it, its swing holding it against the tilt; without one it keeps
    its share of the hull's tilt (`InteriorCamera::hull_follow`, 0.3, *ours*); a free
    camera keeps only the shock pendulum (*ours*: it flies, it does not hang). The room's
    pendulums step on the snapshots' hull poses and take the same jolts as the outside
    views (`view::camera_jolts`), applied as `InteriorCamera::swing`. The gun chains carry a shock pendulum
    (stock deck gun and sight: `Elasticity` 50, `Dumper` 0.9, `MaxAngle` 45°, `Coef` 0.2;
    2 cm: 35, 0.95, 15°, 0.2; 3.7 cm: 45, 1, 45°, 0.03); a camera without one borrows the
    deck gun's (*ours*: a near blast kicks every station). A blast is near by the
    concussion's rule (`audio/mixing-rules.md`, "Concussion"); its impact is the strength
    falling with the square of the distance beyond 5 m; a collision's strength is its
    closing speed, from the other hull (*ours*). Stabilised aiming views ("No stabilize
    view" off) drop the hull's part, its tilt and the swing it drives, and keep the
    kicks. The pendulums are a function of the shown poses, the events and the time step;
    another view, a step back in time or a step over 0.25 s starts them at rest (*ours*).
  - near blasts (`View::screen_fade`, `view::frame::blast_fade`): a two-stage fade toward
    black (*reference*), down over 0.15 s and back over 1.5 s, as deep as 0.8 × the blast's
    closeness (1 at the boat, 0 at the edge of the near range; the times and depth
    *guess*), the deepest of the blasts; the compression drop is the attention rule for
    explosions within 2 km (`simulation/attention.md`). The window feeds every batch of
    events to `View::on_events`, advances the pendulums once a frame before the view's
    frame (`View::advance_sway`) and gives the fade to the renderer
    (`scene::set_view_filters`, `Renderer::set_screen_fade`): the main view's 3D picture
    is darkened toward black before the interface and overlay are laid over it, so the
    interface stays readable (*ours*).
  - mission start (`view::frame::start_fade`, `View::mark_shown`): the picture fades in from
    black over 3 s of shown game time from the first frame the window draws (*reference*;
    from black, *ours*; `rendering/frame.md`); headless stills show none. `View::screen_fade` gives
    the renderer the deeper of it and the near blasts' fade.

Effects, sinking ships, gunfire and air combat, star shells and hedgehogs: `rendering-effects.md`.
