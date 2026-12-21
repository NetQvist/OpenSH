# Rendering: hulls in the water

## Hulls in the water

The sea deforms round the hulls instead of being cut flat by them. Code: `src/hullwater.rs`
(input types) and `src/hullwater/` (`profile.rs` and `cut.rs` the hull's profile and its
cut against the sea, `laws.rs` the strength of each station's crossing from its motion, `sample.rs` the
footprint, `layout.rs` the map's layout, `field.rs` the CPU's queries of it and the
draining particles, `spray.rs` the spray thrown at the crossings; unit tests in
`tests.rs`), the map's texture and uniforms in `src/pass/ocean.rs` (bindings 6
and 7), its build on the GPU in `src/pass/ocean/hull_map.rs` and `shaders/hull_map.wgsl`, the sampling in
`shaders/ocean.wgsl` (`hull_map_at`), the call `Renderer::set_hull_water` (a separate
per-frame call; the effects, draw and frame inputs are unchanged). The intended look:
the low bow wave and foam hugging the hull and the pale patch of
white water over a boat going under and the boat awash for 10–15 s in a crash dive;
the rise and sink rates about 1.2 m/s.

The same cut and crossing ages drive the wet sheen on a nearby submarine
(`lighting.md`, "Light on submarine paint").

- **Input.** Per hull: centre at the waterline, heading, speed, length, beam, the deck's
  height above the sea level (negative: under water), the vertical speed, seconds since
  the deck last crossed the sea level (infinite: long ago) — all three of the calm-water
  pose (`UnitView::position.y − heave`): a surfaced boat riding a storm's waves neither
  dives nor surfaces with each crest (the heave once drove the surfacing bulge, a hump of
  water over the whole casing in very heavy seas), the tower's offset and height
  a seed and the waves' wash at the waterline (`wash`, below), the pose's pitch and roll,
  and, for a hull whose model gave a profile, its cut's stations (`HullWater::cut`, "The
  cut"). Stateless: the caller times the crossings, so a frame renders the same after
  any history. Up to 16 hulls within 3000 m, nearest first.
- **The cut.** Each class's hull profile is taken from its model once as it loads
  (`opensh_fxdata::hull::hull_profile`, kept in `HullShape::profile`; about 1 ms for
  stock's Type VIIC, 6.5 ms for GWX's): 125 slices across the hull from its stem to its
  stern, each with its keel, its deck and its half breadth at 8 heights between them, and
  the tower (its ends, its top, its half breadth). The model's drawn parts count, whatever
  file they come from (stock's tower file carries the whole casing, the packs' hulls their
  own deck), but for the guns (`Model::turrets`) and the masts and periscopes
  (`Model::extensibles`). Each slice cuts the triangles with its plane; its keel is the
  lowest point; its deck the median of the tops of 64 columns across the middle half of
  its breadth, so rails, the jumping wire, aerials and tubes leave it; the tower is the run
  of slices round the highest deck (at least 1 m over the hull's median deck, *our
  choice*) whose deck stands more than 0.3 m over that median (*our choice*: its platforms
  and fairings), and the deck under it runs straight between its neighbours. Each frame
  every hull with a profile sent to `set_hull_water` is posed and cut against the sea
  (`hullwater::cut_hull`; `opensh-present/src/effects/cut.rs`): per slice its posed keel
  and deck, the drawn sea's height there (the waves, read once per station and
  interpolated; the hull's own water is left out), its immersion (0 clear … 1 under), the
  half breadth where the sea cuts it, whether the deck is out and its vertical speed
  against the surface (heave rate plus pitch rate times its lever; the waves' own rise is
  not known there); per hull the waterline's first and last slices and how far the
  tower's top stands out. Every fourth slice is a station (32): the map gets each
  station's half breadth and relative wave height from the drawn cut, and its deck, vertical speed and crossing
  timed against the calm sea level (the boat's calm-water pose, `UnitView::wave_pitch`
  and `wave_roll` taken off like the heave: a storm's waves do not make her surface
  again), each crossing interpolated between the calm poses of the last 42 s
  (`EffectsTracker::observe`) and the frame's. So a bow-up boat's bow breaks the surface
  first and its surfacing looks start there, a crash-diving boat's bow goes under first.
  The map takes from the stations: the plan (straight between them, the stem's and
  stern's breadth at the ends) instead of the fixed boat-like plan, the steady waves on
  the part piercing the sea (its ends from the game's piercing span) instead of the whole
  length, and the surfacing, diving, wash, contact and deck mask of each station, blended
  between the two round a point. The instantaneous freeboard is the calm deck height
  less the relative wave height. It controls the wash, contact, steady-wave weights,
  welling and deck mask. The calm crossing still selects the draining or diving effects.
  Hulls without a profile (placeholders) keep the whole-hull scalars and the generic plan.
  `--hull-cut` (headless, with `--screenshot`) draws the player's boat's cut over the
  still and prints its summary. Unit tests: the profile of a synthetic boat with a tower
  and a rail and of a fine bow with a sheer; a level hull's slices crossing together, a
  pitched one's from the bow; the vertical speed with the pitch rate; the stations' looks;
  in the game a level and a bow-up boat's stations (`effects::tests`); real data
  (`#[ignore]`): stock's and GWX's Type VIIC profiles.
- **Contact shading.** The fourth channel stores the strongest nearby hull's
  waterline mask, fading over 45% of the beam (2–5 m) and with deck immersion.
  The displaced sea darkens by up to 22% before foam lighting, fading with
  unresolved waves. It ramps up from rest to 2 m/s with the wash.
  Nearby submarines also have a narrower band at rest. The two sides of the
  model's cut share their sampled heights with the paint (`lighting.md`, "Light
  on submarine paint"). `boat_rim` turns the reflection and shades the water
  within 0.85 m of the side, where its height matches that side. The animated
  foam grain breaks up the curl. Short eddies move aft along the cut. Speed,
  wind and crest height control their slope and foam. They fade with pixel
  footprint. The stronger shadow wins. This band affects only the upper surface.
- **The map.** 256² texels of height, foam, aerated water and contact (`Rgba16Float`, one
  layer of the hull map texture), centred on
  the hull nearest the camera, `clamp(3.2 L, 160, 420)` m across, its texels anchored to
  that hull (centred on it, not snapped to the render frame: a steady hull rasterises the
  same wherever the camera and the render origin are, `map_texels_follow_the_hull_not_the_camera_or_origin`),
  faded to zero over its outer eighth. Built on the GPU each frame ("On the GPU"; only
  the hulls' bounding boxes are rasterised); no hulls, or no sea,
  or `EffectsSettings::wakes` off: the shader skips it (frames are byte-identical to frames
  without the call, `tests/it/gpu_hull_water.rs`).
- **More than one map** (an enhancement of ours; do not reduce it back to one map). Up to
  `GraphicsSettings::hull_maps` maps (graphics option `HullMaps`, 1–8, 4 by default; 1 is
  the nearest hull's map alone), each a layer of the texture (`hullwater::MAX_MAPS` = 8
  layers, 5.5 MiB with their mips). The first is the map above, round the hull nearest
  the camera. Going on by distance, a hull that lies whole within a map's unfaded inner
  part (its centre within the inner three quarters less half its length) is drawn into
  that map; else, while maps are left, a hull under way (over 0.5 m/s) or whose deck
  crossed the sea level within the settling time gets a map of its own, laid out like the
  first round it; else it is drawn into the first map its reach overlaps, clipped at its
  edge (as all hulls were with one map), or not at all. Every hull is drawn into exactly
  one map, so the maps' heights add and the foam, aerated water and contact take the most
  of any map (`MapLayout::plan`, `HullField::sample`, `ocean.wgsl` `hull_map_at`), and a
  convoy's ships and its escorts keep their bow crests, troughs and stern waves rather
  than only the nearest hull's. Which hulls get maps depends on the camera like any level
  of detail; what each map holds does not (anchored to its hull). The lingering foam is
  fed from every map (`lingering-foam.md`). Unit test
  `the_nearest_hulls_under_way_get_maps_of_their_own`;
  `gpu_hull_map_matches_the_cpu_reference` checks every map of a convoy spread over five.
  Cost: the GPU build runs once a map in use (the footprints are evaluated only in each
  hull's box, so the build's cost follows the hulls, not the maps); the ocean shader reads
  each map in use at every vertex and five times at every fragment, a bounds check and no
  read where a point lies outside a map. Measured on the frame benchmark's convoy by day
  (stock, 1920×1080, high settings; the boat's map and three ships under way 0.5–0.8 km
  off, two alternating runs each): GPU 1.88–2.10 ms a frame with one map, 1.50–1.72 ms
  with four; CPU work 11.4–12.5 against 9.4–11.1 ms: the four maps cost less than the
  runs' spread.
- **Under way** (damped as the deck goes under): a crest of height `A` heaped against the
  sides of the fore body, steep at the stem (rising over 0.07 L to its top at 0.1 L), then
  running aft over about 0.2 L (to about the tower) and falling off outboard over `0.35 beam
  + 0.02 L` (a steep outer face, so the cut foam on it reads as a broad white band from near
  the water; at 16–17 kn the water heaped along the
  fore body, the saddle tanks partly awash), a
  trough along the after body (−0.45 `A`, 0.3 … 0.92 L; −0.6 bared the hull's dark
  bottom below the saddle tanks along the whole after body), the stern wave (0.5 `A`, its crest one crest length
  behind the stern so it rises from the transom) and diverging crests from
  the shoulders (0.44 and 0.32 `A`) at the Kelvin slope; the map holds nothing more than
  2 % of the length ahead of the stem beyond the bow wave's own rise (unit test). The
  height `A` (`hullwater::bow_wave_height`) is a share (1.0, *our fit*:
  at 16–17 kn the water heaped to about the saddle tanks'
  top along the fore body; it was 0.8) of the highest bow
  wave on the stem, `2.2 tan α · U²/g / (1 + F_D)` (Noblesse, Hendrix, Faul and Slutsky,
  J. Ship Research 50, 2006; `α` the waterline's half entrance angle, `beam / (0.6 L)`,
  `F_D = U / √(g D)` the draught Froude number with the draught estimated as 0.45 beam,
  0.8 … 9 m), divided past hull speed by `1 + ((F_L − 0.5) / 0.4)²` (`F_L = U / √(g L)`:
  a light fast craft rides over its waves). It was `0.5 · U²/2g` times a size factor,
  which heaped a 33 m motor boat at 35 kn into a 9 m mound. The share saturates towards 1.0 m (`tanh(a / 1 m)`, *our fit*:
  big ships keep a low bow wave at speed) before the fall-off past hull speed.
  Results: 33 m craft at 35 kn about 0.4 m, destroyer at 30 kn about 1.0 m, merchant at
  10 kn about 0.7 m and a 67 m boat at 16 kn about 0.7 m. Bounds (unit test `bow_wave_height_stays_within_its_froude_bounds`): the
  highest and lowest water round a hull stay within 1.0 m below `F_L` 0.3, 1.2 m up to
  0.55 and 0.7 m beyond. *Bow wave regime* (`HullWater::bow_churn`): by the same
  authors' criterion the crest is steady and overturns as a smooth sheet while
  `4.4 tan α / cos α ≤ 1 + F_D`; a fuller bow below that speed churns unsteadily and
  stands at about the speed head `U²/2g`, no higher (Noblesse et al., J. Fluid Mech. 600,
  2008; `effects/wake-physics.md`, section 2 and "What this means for OpenSH", 8). The
  churn is 0 at the bound and 1 at 1.25 times it (`BOW_CHURN_FULL`, *ours*), with `α`
  from the cut's waterline over the first tenth of the wet length where the hull has its
  cut (else the estimate above) and the draught the cut's entry draught; a churning bow
  wave is capped at `U²/2g` (`HullWater::bow_wave`). The boat's fine bow (about 12°)
  never churns; a freighter's full one (20° and more) churns below about 12 kn
  (`a_full_bow_churns_at_low_speed_and_a_fine_one_never`). Crests along the hull are at least 4 m long (`MIN_FEATURE`) and
  the diverging crests at least 2 m wide, so the 0.6 … 1.6 m texels of the map and the
  ocean's mesh hold them. The foam
  and spray of the bow band and the stern trail stay with the wake (Effects).
- **White water on the heap.** Foam (0.8 at most) where the water is heaped along the
  fore body, only on the crest close against the side (`smoothstep(0.55, 0.85, bow / A)`;
  spread out to a tenth of the heap's height it drew a rounded white blob round the bow);
  a churning bow wave (above) white over more of the heap, up to 0.95 from 0.3 to 0.7 of
  its height (mixed by the churn, `hullwater::steady_terms`, `hull_map.wgsl`;
  `gpu_a_churning_bow_wave_whitens_the_stem`),
  and on the stern wave's top; the ocean shader cuts it like the wake's foam (crisp
  patches, not a translucent lace). Its outer face looks towards a camera near the
  water, so the white along the fore body shows from water level (at
  16–17 kn); the band of foam beside the
  hull is the wake's (Effects).
- **Waves washing along the waterline** (`HullWater::wash`, 0 … 1; at rest or under way):
  white water `0.9 · rim` and aerated water `rim = wash · smoothstep(−1, 0.3 m, deck) ·
  e^(−outside / (0.8 + 0.06 beam))` outside the waterline (a band about a metre and a half
  wide; none in a calm sea, the water's height unchanged; unit test
  `waves_wash_a_white_rim_along_a_stopped_hull`). The game measures it from the sea: the
  spread of the sea's height at six points beside the hull (bow, middle and stern, each
  side), `0.8 · smoothstep(0.3, 2 m)` (`opensh_present::effects::waterline_wash`, *our fit*:
  two boats stopped in a 10 m/s wind show a faint
  rim of disturbed water at the waterline, in a storm some white water round the hull),
  a function of the sea at the game's time.
- **Run-up on a boat**. At each station the presentation samples the displaced
  sea on both sides at the measured half breadth. Half the difference in water
  height, less the vertical offset of the rolled starboard rail, gives
  `HullStation::cross_wave`. The hull map interpolates this across the beam
  around the centre cut. The lower rail or the side facing a crest can wash
  over first. The calm crossing clocks still use the centre line.
  - The side ridge takes 55 % of local rise (up to 0.75 m) with a shallower return
    trough. It fades with immersion. The steady heap and trough weaken over one beam.
  - After masking steady waves, `run_up` carries a crest over the deck, losing
    9 cm of head per metre inboard with full coverage at 12 cm of excess head.
    The higher of the sheet and the surfacing film wins.
  - `DeckWater` retains water on both halves of each station. Gravity transfers
    it downhill as the boat rolls. The sheet drains by `drain_time`, detaches
    as the rail clears the sea and feeds the wet paint and the active outlet
    on its side. A boat without outlet nodes uses procedural streams. Repeated
    views at one game time share a sample. Rendering exerts no force on the boat.
- **Placement.** The model's origin is the surfaced waterline (the sim's surfaced draught is
  the model's keel, `documentation/simulation/depth/datum-and-buoyancy.md`) and the renderer draws the hull where
  the game puts it: no draught offset of its own.
- **Surfacing.** While a station rises within 6 m of the surface the water wells up over
  it and turns pale, the first foam showing as the casing nears the top. After its deck
  breaks the surface: water left on the deck draining off (drawn as the sea surface over
  the deck, white), foam round the hull fading over about 4 s, aerated water over 8 s,
  and at rest rings spreading at 2.2 m/s, gone by 40 s (`SETTLE_TIME`); particles pouring
  off the deck edges for 10 s (boats without a stream set; the packs' boats pour their
  data's streams, below) and spray thrown up at the break. How much of each: "From the
  motion".
- **From the motion** (`hullwater/laws.rs`, mirrored in `hull_map.wgsl`). Each station's
  looks take their strength from how it met the water: the speed it crossed at, normal to
  the hull, `v = √(w² + (u sin θ)²)` (`w` its vertical speed through the calm surface
  when it crossed, `u` the forward speed and `θ` the pitch then, all timed by the game,
  "The cut"), how deep it lies and how fast the water drains off it. Hulls without a cut
  cross at the reference 1.2 m/s (`REFERENCE_RATE`),
  which draws the old fixed looks. Laws (constants *our fit* to that rise and to stills
  of the five cases below):
  - *Welling*, while rising with the deck under (−6 … 0.5 m): a dome `0.8 v (R/(R+D))²
    √(2 (R+D)/g)` (`R` half the beam, `D` the deck's depth; the surface's rise over a
    rising cylinder, for the time a hump that wide takes to slump), at most 1.0 m
    (`WELL_MAX`), its footprint `0.5 beam + |deck| + 1` m out from the hull, pale
    (aerated) in proportion; none once sinking.
  - *Water on the deck* as it breaks out: `h = 0.65 (v b/√g)^⅔` (`b` the casing's half
    breadth, a quarter of the beam: the depth that runs off the deck in the time the deck
    takes to rise through it), at most 0.8 m (`FILM_MAX`; 0.45 m at 1.2 m/s, the old fixed
    sheet). It drains over `2 b / (√(g h) + 0.5 u)` s (over the sides at the gravity-wave
    speed of its depth, aft with the flow at speed). The film rides on the actual
    deck above the wave and drains into a 2 m shoulder at its edge. A falling
    wave can draw the sea away from the film. The sheet bridges at most one
    film depth of extra drop, then the falling streams take over. It fades out
    between 6 and 3 cm. The dome tapers in from 6 to 5 m below and out over the
    first 0.5 m above the local surface.
  - *Shed water*, `h / 0.45 m`: the foam and aerated water off the deck edges, the draining
    particles (their rate `shed`, at most 2, falling over 3 s; carried aft with 0.7 of the
    forward speed) and, at rest, the rings (times `1 − u / 2.2 m/s`: under way the hull
    outruns them).
  - *White water*, `1 − e^(−(v / 1 m/s)²)`: the break's foam and the spray. Going under
    the sea closes over the deck at `√(v² + (0.2 u)²)` (the flow over the deck at speed):
    the foam over the hull, the tower's swirl and inward ring and the aerated water
    (0.25 + 0.75 of it) scale with its white water, so a crash dive at speed goes under in
    white water and a slow dive quietly. Two crests close in from half a beam
    either side at 2.2 m/s, decaying over 2 s. The station's sink rate sets the
    central drawdown and the height returned at the crests
    (`a_diving_deck_draws_the_two_crests_together`).
  - *Trail*: under way (`smoothstep(0.5, 2 m/s, u)`) the shed water of the stations that
    broke the surface falls behind the hull, a foam and aerated band beside and behind it
    (2 m wide at its front, widening 0.08 m per metre aft) from the youngest shed water,
    held 3 s at its station, to the oldest, `u t` behind its station, fading over 12 s
    (at most 1.8 L long). Stopped: none (the water runs off all round).
  - *Bow wave from the entry*: the steady waves stand on the stations where the hull enters
    the water (the bow wave, its diverging crest, by the deck at the waterline's first
    slice; the trough, the stern wave and its crest by the last), `smoothstep(−2, 0.3 m,
    deck)` each, and the bow wave's draught Froude number takes the immersed entry's
    draught (the deepest keel under the sea over the first tenth of the wet length, 0.8 …
    9 m) instead of 0.45 beam.
  - *Spray* (own particles, `spray.rs`): a station breaking the surface at more than
    0.3 m/s throws drops at its crossing speed for 1.5 s (fading 0.5 s); a deck going
    under at speed throws them for 4 s (fading 1.5 s), only on hulls without a stream set
    (the packs' data splashes the dive). 30 drops a second per metre of deck edge at full
    white water, at most 600 a hull (`SPRAY_MAX`), each living `2v/g + 0.4` s (0.5 … 2 s),
    with width `min(0.18 + 0.12 v, 0.72)` m varied by ±20% (*our fit*).
    Streaks follow 0.08 s of outward, vertical and aft motion. The aft component
    is 0.7 of the hull's forward speed. Drawn within
    1.2 km, scaled by `particle_density`. The data's bow spray and bow splashes are left
    as the data has them.
  - *Streams*: a stream set's node coming out of the sea runs its generator at a share of
    the data's rate, the water its station carried out against the reference surfacing's
    (whose look the data's rates draw), `0.2 … 1` (`stream_strength`); nodes going under
    run the data's rate (its speed windows gate them).
  The five cases (GWX Type VIIC): *surfacing stopped* (0.3 kn, the whole deck breaks level at about 1.1 m/s):
  a 0.6 m dome before the break, 0.35 m of water over the casing, white all round, rings,
  no trail; *at 3 kn* the same with a trail of shed water along and behind the hull; *at flank* (7 kn, bow 8° up) the bow
  stations come out first at only about 0.25 m/s (the boat levels before the deck
  breaks), a lower dome over the fore body, little water on the deck, the bow wave on the
  wet entry from the moment the bow is out, and a trail of shed water 70 m long; *crash
  dive from 16 kn*: the bow goes under at about 0.65 m/s at 15 kn, white water over the
  fore body and spray at the deck edge, the swirl at the tower; *slow dive at 2 kn*: the
  sea closes over with little foam. Unit tests: the laws rise with the crossing speed and
  the forward speed and stay within their caps, a crash dive whiter than a slow one, a
  stopped rise with rings and no trail and a moving one with a trail and no rings, more
  water on a deck that came out faster, the steady waves on the wet entry, the spray's
  cap, the streams' share.
- **Streams from the hull.** Where a set's boats carry a stream set (the other sets' boats: a
  `<class>StreamSet` node under the model; stock's boats carry none and show none), each of its nodes starts its library
  generator as the node crosses its level (`Depth` × 10 m) in the generator's direction
  (`WaterSurfaceTransition`: `Diving` false, coming out; true, going under), against the
  sea as drawn (`UsePreciseWaterHeight`: the waves plus the boat's own water,
  `hullwater::hull_water_height`) or against the calm sea (the boat's depth, the waves'
  heave left out). A started generator runs once over its `LifeTime` with its rate curve
  (the casing's drains fall to nothing in 2.5–3.5 s, the tower's in 10 s); a newer start
  cuts the older run short. Nothing is added to the data's run: the long pour of a
  surfacing boat comes from her nodes coming out one after another as she settles to her
  trim (the last metre takes 10–20 s) and from the waves lapping the low rows, each lap
  starting them again; a bow that plunges restarts its rows the same way. Every node of
  every boat within 1.5 km is timed, player and AI, while the boat is within 15 m of the
  surface; surface ships carry no set. A boat with a set draws none of our own water off
  its deck (the procedural deck drain, above, is for the boats without: stock's).
  - *Game side* (`opensh-present/src/hull_streams.rs`): the set read with the model
    (`hull_streams::read`: the nodes' places and turns in the model, the generators by
    their links into the library, each with its bitmaps as the hull spray reads them);
    `StreamMemory` keeps each node's last two starts. Calm-sea crossings are timed on the
    simulation's snapshots (`EffectsTracker::observe`), each between two snapshots by
    interpolation. Wave crossings use each node's signed clearance interpolated
    between frames (`EffectsTracker::build`). On a boat's first frame, including a
    headless still, each node looks back over the generators' reach in half-second
    steps. The snapshot history supplies the boat's height, pitch and roll, so a
    bow that dipped and rose starts its own drains. Outside the recorded interval
    the hull's vertical speed estimates the earlier height. The boat's own water
    stays in the hull frame. The waves are sampled along the estimated track
    with the simulation's point sampler of the same field (the session's
    sea, `EffectsTracker::set_sea`; in a window one built from the scenario's seed,
    `set_sea_seed`, once per sea state), its difference from the drawn sea at the node
    now carried back, sampled once per 2 m cell. Short dips between samples can be missed.
  - *Renderer* (`effects/hull_streams.rs`, `HullStream`): stateless like the hull spray,
    whose flight, merging and distance rules it shares; each particle's birth within the
    run is kept only where the run's rate allows it; the particles hide under the sea as
    drawn. Each node has a stable seed and staggered emission times, independent
    of which other drains are running. Attached sideways jets start narrow and
    curve under gravity. As the rate curve falls, their reach shortens. Thin jets
    spread the same coverage over more drops to reduce flicker. The streaks follow
    local flow and take the hull's motion as well for temporal rendering.
    The drops are white at 1.4 of the data's
    colour (`WATER_WHITE`: thin falling water lit through, near white even on the shaded
    side), with none of the wake's tint, and only 0.025 of the world's wind on the water
    moving with the hull (`LocalMovement`; the hull spray's `LOCAL_WIND`). Bitmaps the data
    lays flat (`Alignement` 2, the rings) lie on the sea as the data effects' do. Each
    node's sprites stay as thin as its drops within 150 m (`THIN_RANGE`: never grown for
    the particles they stand for, so a row of slots reads as a row of separate falls;
    beyond, as the hull spray's), with the full 24 sprites a bitmap within 60 m.
    Larger airborne drops narrow, fade and stretch along their velocity so
    closely spaced emitters merge less into bright clumps. Flat surface rings
    keep their own shape. The nearest streams within 800 m share a hard
    limit of 12 000 particles, the sprites thinned by `particle_density` where the
    generator's `IsDensityModifierActive` asks for it (`effects/data-effect-choices.md`).
  - *Cost* (headless, release, the OAE Type VIIC surfacing, one frame): up to about 120
    nodes running at once and 100–1 300 particles close up; laying them out about 1.3 ms;
    the first frame's look-back about 4.5 ms for the boat's 242 nodes (once per boat as it
    comes into range; afterwards one sea query per node per frame).
- **Diving.** White water washing over the deck as it goes under, a shallow depression over
  the hull, the sea closing behind the tower with a swirl of foam and an inward ring, as
  strong as the sea closes ("From the motion"); gone once the deck is about 6 m down.
- **On the GPU.** The CPU lays the map out each frame (`hullwater::MapLayout`: the hulls
  in range, each with its stem and heading relative to the map's centre, its bow wave
  height, the texels it reaches, its whole-hull looks, trail and steady-wave weights and
  its cut's 32 stations with their looks and relative wave heights, about 20.4 KiB
  of uniforms). A compute pass recorded
  before the forward pass (`hull_map.wgsl`, `build`) evaluates every hull's footprint on
  the even texels round each texel and interpolates (the footprint's features are wider
  than a few texels), sums the heights, keeps the most foam and aerated water of any hull
  and fades the edge; then one dispatch per coarser level averages 2×2 texels of the level
  below (`downsample`). The footprint is written twice, in `hullwater/sample.rs`
  (`hull_sample_amp`) and in the shader: keep both in step. The CPU's own reads of the
  map (the particles' sea surface: hull wash, draining decks) go through
  `hullwater::HullField`, which evaluates the same texels where asked, each lattice point
  at most once per frame, so a query reads exactly what the map holds at level 0
  (`hullwater::build_map`, the whole map on the CPU, is the tests' reference).
  `gpu_hull_map_matches_the_cpu_reference` reads every level back: within the half
  floats' rounding of the reference under way among other hulls, surfacing, just
  surfaced, diving, for a fast destroyer and for cut hulls (bow up surfacing, its fore
  stations out; bow first diving; at flank with the bow broken out 4 s ago, its trail and
  its bow wave on the wet entry; a stopped rise; a crash dive at 8 m/s).
- **Ocean shader.** The map carries a full mip chain (2×2 box means, built on the GPU).
  The vertex stage adds the map's height at the displaced point from the mip level of the
  grid's spacing there (`log2(radial spacing / texel) − 1`, the radial spacing being three
  angular ones; `hullwater::mesh_lod`): far from the camera the coarse mesh draws the hull's waves
  low-passed instead of catching a crest on one vertex and missing it on the next (sharp
  spikes whose size changed with the camera distance). The map itself does not depend
  on the camera (for one hull; its texel follows the hull nearest the camera). Unit test
  `hull_water_height_is_the_same_from_any_camera_distance` draws fixed points through the
  real grid's triangles from 20, 80 and 300 m: never beyond the water's own extremes, and
  within 1.5 mm per metre of camera distance (about a pixel and a half on a 1080-line
  screen at 60°) plus 2 % of the peak of the water's height. The fragment stage adds
  the slopes of the same level (central differences over one of its texels) to the
  normal, and its foam (full detail, broken by the foam pattern) and aerated water to the
  wake's. The wake's particles sit on the full-detail height. In streaking
  seas a crest adds lace where the moving hull's contact map meets it.
  The local height, the contact weight and the square root of the wind streak
  strength control this extra foam. The map, surface geometry and particle
  positions stay independent of this shading step.
- **Particles over the deformed sea.** The hull wash, the propeller wash and the draining
  water sit on the sea plus the map's height.
- **Game.** `opensh-present/src/effects/mod.rs` (`EffectsTracker`): every live ship (deck 4 m, never
  crossing) and every boat with its reference point less than 15 m down; the whole hull's
  deck is 0.3 × beam above the reference point (*our choice*), the stations' decks the
  profile's; the vertical speed is smoothed over about 2 s and the crossing is timed from
  the snapshots. A hull with a profile is framed on it (its middle and length) and its
  tower's height over its deck is the profile's.
  The viewer: `--surfacing <s>` and `--diving <s>` (seconds since the deck crossed;
  negative: before) with `--ocean`; `--no-hull-water` leaves the sea flat for comparisons.
- **Cost.** The footprint is evaluated on every second texel and interpolated, and each
  term only where it is not negligible (the steady waves inside the Kelvin wedge, a
  crossing within its rings). On the CPU the layout costs about 0.02 ms a frame (game,
  convoy at the bridge, release); the map built on the CPU and uploaded with its mips
  (683 KiB of `Rgba16Float`) took 1.0–1.4 ms there (one boat under way about 0.7 ms in
  isolation, the half-float conversion 0.3 ms of it). The ocean shader adds five texture
  reads per sea fragment inside the map and one per vertex. Stress frame (`tests/it/stress_render.rs`, 1920×1080, ten hulls): all
  effects 7.3 ms (1.7 ms CPU record) without, 12.9 ms (4.6 ms) with the hulls in the
  water on the test machine (whose timings varied by about 2 ms between runs). The cut
  adds about 0.012 ms a hull a frame on the CPU (release; pose, 125 slices, the stations'
  crossings over the history), before the two extra rail samples per boat station.
  On the GPU a cut hull's crossing
  terms are evaluated for the two stations round each lattice point.
- **Not yet.** Fore-and-aft flow between stations, the waves' own rise and the
  hull's own water in the cut, ships' decks from the profile
  (a ship's superstructure counts as deck), the sea level on the hull's own deck seen
  from the bridge, and waves reflected out to sea from a stopped hull.
