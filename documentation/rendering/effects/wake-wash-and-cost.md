# Rendering: effects, mast feathers, hull wash and wake cost

Part of [effects](README.md); see also [wakes.md](wakes.md) and [wake-foam-trail.md](wake-foam-trail.md).

- *Mast feathers* (`opensh_present::effects`, `mast_heads`; `opensh_assets::masts::waterline_masts`,
  kept in `HullShape::masts`): every mast of a boat's model that can cut the water leaves
  its own feather while its head is above the sea and the hull (tower included) is under:
  a narrow hull wake 2 m long whose stem is 0.1 m behind the head, as wide as the mast's own
  geometry (its node's parts across the beam) but at least 0.4 m (`FEATHER_BEAM`; the
  periscopes' tubes are 0.15–0.2 m), with the data's mast strip of its class where there
  is one (the stock Type VIIC's periscopes: 5 s, ±1 m, full white from 5 m/s). The masts are the model's `obj_Extensible` /
  `obj_Snorkel` parts: the attack and observation periscopes, each at its drawn head
  raised by its own share (`UnitView::periscopes`, the share the world draws the mast
  with), and the other masts (aerial and radar masts, a snorkel) where the model draws
  them (they do not rise in OpenSH). Every boat, not only the player's, and independent of
  the camera and the station (the feather was once tied to the periscope looked through:
  the other scope, raised beside it, left none). A model without masts (a placeholder)
  leaves one feather at the player's periscope height over the watch point. The Type VIIC
  as assembled has no snorkel among its extensible parts in any set (the XXI's tower has
  one, `notes/formats/sim/objects.md`, `obj_Snorkel`); the data's spray generators
  are all at the stem and the stern (`notes/formats/val/spray-and-exhaust.md`, "Spray generators"), so a mast
  has no spray data of its own: each feather is the same narrow hull, and its stem spray
  is the hull wash's below, thrown to the speed head `U²/2g` (0.12 m at 3 kn, 0.5 m at
  6 kn, 0.9 m at 8 kn: the water runs up a surface-piercing post's face to its stagnation
  height and sheds as spray from about 1 m/s; `wake-physics.md`, section 4 and "What this
  means for OpenSH", 7; a body shorter than `POST_LENGTH` 5 m is a post). Its white lasts
  the data's strip (5 s stock); without one about 2.5 of its lengths of run, at least 2 s
  (`wake::strip_time`): a streak a few metres long, gone within seconds of the mast going
  under, as the feather wake ends with the head (`opensh_present::effects`, the feather
  falls over `EXPOSURE_FALL`).
- *Hull wash* (particles, `wake::wash`; with `particles` and `wakes` on and a sea; the 8
  nearest surface hulls within 1.5 km faster than 1 m/s): only the spray at the stem. A
  class with spray generators in its data throws its stem spray from them instead, for
  every hull (`particles.md`, "Hull spray"); the drops below stay for the rest.
  The white water along the hull is the sea's own soft foam (above) lying on the water the
  hull heaps up (`documentation/rendering/hulls-in-water.md`), not particles: observed in
  the original stock game at 16–17 kn, nothing stands up from the foam along the sides
  (`notes/observed/presentation/wake.md`). (Upright sheets of foam sprites heaped along
  the waterline drew a misty grey bank beside the hull and were removed.) Drops thrown up
  and out at the stem (the bursts' stem point, below; up to `0.3` of `1.2 U²/2g`, a mast's
  feather to `U²/2g`, above; gone in 1 s; small dense drops,
  `(0.25 + 0.18 h)` m at opacity 0.6: larger, thinner puffs read from above as grey discs) and *bow bursts*
  (`wake::bow_bursts`): when the bow slams into a crest, a fast sheet of water is thrown up
  and outward from the stem, breaking into streaks of droplets, 2–4 m up, wider than the
  hull, falling back within about 1–2 s and left behind as the hull runs on (observed
  screenshots; the data's bow spray generators: `Life` 0.75–4 s, `Size` 0.2–0.4 m growing
  to 1.5 ×, rates 250–1000 a second each, white and opaque early in life, emitting only within
  a height window of the sea, `FastGenHeightControl`). Each particle flies ballistically:
  thrown up at `(3.5 + 5.5 r)·h` m/s and out to its side at `(1.5 + 3 r)·h·load` m/s
  (`h = 0.6 + 0.5 slam`, `load = 1 ± bow_sweep` larger on the advancing side).
  The launch point follows the stem's lateral motion through a turn. Horizontal
  velocity approaches the wind exponentially, at 0.35/s for sheets, 0.75–1.4/s for
  drops (smallest fastest) and 3/s for mist. These rates are visual estimates.
  Streaks follow the flight velocity. Vertical launch speed decays at 0.6/s
  under a separate gravity term. Drops end when they meet the sea.
  Each has its own share of the life (0.4 to all of it, `BURST_OWN_LIFE`)
  and spreads as it flies, up to 1.85 × wider (`BURST_SPREAD`), thinner by as much, less
  of a streak, and thinner still as it falls back (*our fit*: the burst ends as thinning
  mist; with one life for all, its last drops hung over the deck as a row of like
  upright streaks at one height). The bow generators' speed window sets when they throw
  (`FastGenSpeedControl` `Min`, `Max` in 10 m/s: the Type VIIC's 2–5 m/s, destroyers'
  2.5–10, merchants' 1.5–4): none below `Min`, at `Min` the opacity, life and size scaled
  by its `MinParameters` (the VIIC's opacity 0.2), growing linearly to full at `Max`
  (`BowSpray::speeds`, `low`); without data `smoothstep(2, 7 m/s, U)` (*guess*). It is gated where the stem was when it was thrown, from the sea now:
  the slam, `smoothstep(0.25, 1.2 m/s, U × slope × load)` with `slope` the sea's rise along
  the stem's track per metre of headway (the water climbing the stem on a front face, none on
  a back face), × the sea's rise there above the hull's mean waterline (the sea at −L/4,
  0, L/4), `smoothstep(0, 0.4 m)` (*guesses*), × the speed window above: bursts
  come with the sea, not on a timer. Each class's bow spray generators set the burst
  (`opensh_fxdata::ship_spray::bow_spray`, read at load with the wake strip, the game's
  `effects::HullStrips` and the viewer's `--wake`; `Wake::bow_spray`; the rule and the
  values per class: `notes/formats/val/spray-and-exhaust.md`, "Spray generators"): the stem point (the
  foremost generators, 0–4 m inside the hull's foremost point, 6–11 m on raked battleship
  and carrier stems; at most half the length ahead of the centre), the particles' longest
  life (their `Life`: 1 s destroyers, escorts and light cruisers, 2 s the boats and
  battleships, up to 4 s merchants), and the rate: 500/s × the generators' thrown rate over
  1000/s (`BURST_RATE_REF`, the Type VII's pair, on which the look was fitted; destroyers
  and battleships 2000, merchants 250–500). A hull without generators keeps half its
  length, 2 s (`BURST_LIFE`) and 500/s. The particle type (`splash_vert01` warships,
  `splash_vert` merchants, `bubble01_alpha` boats) does not change the look: the boat's
  observed bursts are of white spray although its data's are bubbles. The stern's
  generator (low churn, `twirl_soft`) is left to the trail's white wash: nothing stands up
  from the water there in the observations. The gate reads the sea along the stem's track every
  0.1 m and interpolates (`wake::SeaTrack`; the slots are 1–3 cm apart, and reading the sea
  three times per slot was most of the wash's cost): within 3 mm of the sea on metre-long
  ripples (`the_sea_along_the_track_is_the_sea`), the gate within 1 % of reading every
  slot. Three kinds (*our choice*): 76 % streaks of droplets
  (0.16–0.38 m wide before scaling, stretched along their velocity over 0.07 s of flight,
  opacity 0.95 × gate), 18 % fans of water (0.42–0.82 m wide before scaling,
  stretched over 0.12 s of flight, opacity 0.75 × gate, fading from 0.2 of the life)
  and 6 % a thin veil (puffs at opacity 0.12, gone within 0.9 s). No round puffs: clumps
  and mist puffs of 0.25–2 m (the earlier burst) read as cotton balls hanging over the
  casing and a grey haze drifting aft (*observed* on our build). Extinction 0.02 (white
  water scatters on, it hardly shadows the rest of the burst). The spray and droplet
  sprite layers take the sky's light from all round (`effects.wgsl`: not the sphere
  normal's upper share, which left a camera-facing burst at 65 % of the sky light, grey
  beside the foam on the sea). Stateless (emission slots): a few hundred particles for the
  boat during a slam at 16 kn, none between. Not yet: the spray landing as foam on the
  deck and the sea (no state between frames).
- *Cost per sea pixel* (`sample_wakes`; `WakeUniforms::reach`, `WakeUniforms::chunks`):
  a wake's bounding circle spans its whole trail, so it can be hundreds of metres to
  kilometres across, and round a convoy every sea pixel lies inside many of them. Inside
  that circle the hull's own terms (the Kelvin waves, the hull foam and its flow noise)
  run only within the circle round the bow that holds them (`reach.x`; none for a
  torpedo's strip). The trail is cut into chunks of `wake::CHUNK_SEGMENTS` (8) segments,
  each with the bounding circle of its points and their largest half width. The trail is
  skipped when no chunk is within the foam's reach: past 1.1 (a hull's trail) or 2 (the
  other kinds) of distance × ragged / half width there is nothing to draw, and `ragged` is
  bounded below before the trail's noises are known (a hull's trail: at least `0.775 +
  0.05 (texture − ½) + 0.1 (patches − ½)`, its gentle edge letting the bound sit close to
  the drawn foam). The nearest-segment search skips any
  chunk no nearer than the best so far, and the foam loop skips chunks out of reach at
  the pixel's own `ragged`. The picture is the same to the bit
  (`trail_chunks_bound_their_segments`; headless stills of the fleet mission before and
  after), at a fraction of the cost (`../frame-cost.md`, "Wake trails"). The calm band
  (`../ocean/lingering-foam.md`, "The calm band") keeps a surface hull's trail for up to
  ten minutes with the lingering foam on: its part past the foam gets 6–20 points of the
  wake's 64 (and none where the shared 1024 would leave the farther wakes less than 24
  each for their foam, `FOAM_ROOM`: `the_calm_band_never_costs_a_wake_its_foam`), so a
  wake's bounding circle spans more of the sea but its chunks stay few; the Kelvin
  pattern's bend (`kelvin_frame`) is a square root and an `atan2` more per pixel round the
  bow. Measured on the stock convoy by day from the bridge (`tools/frame_bench.py --scenes
  convoy-day`, 1920×1080, high settings, RTX 4090, the build before the wake model and
  after it alternately, three runs each of 600 frames, on a machine shared with other
  jobs): with the band (`LingeringFoam` 1) the GPU total 2.71 → 3.07 ms and 3.60 → 3.85 ms
  in two sets of runs, the forward pass about 0.3 ms more; without it (`LingeringFoam` 0)
  no difference beyond the runs' spread (medians 1.76 and 1.78 ms). The wakes' packing on
  the CPU (`effects`) 0.1–0.3 ms more with the band (the part past the foam densified every
  10 m, `CALM_DENSE_STEP`), none without.
- *Real data* (`opensh-viewer` `tests/it/real_wake.rs`, `real_wake_strips`, `#[ignore]`):
  wake strips in stock 97 (70 `.val`, strip times 5–120 s, median 30 s), OAE 304 (2–400 s,
  median 60 s), GWX 270 (2–120 s, median 60 s); every strip names foam frames; `foam01`
  decodes (128² stock, 512² in both mods).
- *Not drawn by the renderer*: the lag of the wash after a speed change comes from the
  inputs: the speed the game passes (the simulation's, which itself rises slowly) and the
  trail history it passes (see [effects](README.md), Input).
