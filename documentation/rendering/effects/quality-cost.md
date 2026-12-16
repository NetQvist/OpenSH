# Rendering: effects, quality and cost

Part of [effects](README.md) (input types, determinism).

**Quality** (`EffectsSettings`): `wakes`, `kelvin_waves`, `particles`,
`particle_density` (0.1–1, scales every particle count and emission rate, like the
original's particle density slider, `notes/observed/ui/front-end-menus.md`).

**Cost** (RTX 4090, Vulkan, 1920×1080, MSAA 4x; 10 wakes, 2 water columns + 1 explosion,
3 funnels + 2 fires = 1,095 particles; `stress_render_effects_cost` and `effects_shot`):
frame + readback 2.44 ms without effects, +0.25 ms with the wakes, +0.89 ms with
everything (quiet machine; with other GPU work running, +0.6 and +1.1–1.4 ms). CPU record
time with effects ≈ 0.6 ms (particle generation, self-shadow capped at 64 occluders per
group, aerial perspective per group, sort); without ≈ 0.03 ms. With the broader hull wash (second pass; the 8 nearest of the 10 wakes add about 3,900 particles, 5,024 in all): +0.5 ms
with the wakes, +5.0 ms with everything, CPU record 4.3 ms (the wash is by far the largest
particle set of the frame). With the narrower wash and its level of detail (third pass; `stress_render_effects_cost`, same machine): before 2.87 / 3.41 / 7.27 ms
(off / wakes / all), CPU record 3.76 ms, 5,024 particles; after 2.60 / 3.19 / 4.38 ms, CPU
record 1.19 ms, 1,943 particles. With the hull wash reduced to the stem spray and the
cut foam on the sea (`effects_shot`, best of six runs each, same machine with other GPU
work running): before 2.63 / 3.83 / 5.43 ms (off / wakes / all), CPU record 1.84 ms,
2,004 particles; after 2.73 / 3.97 / 5.03 ms, CPU record 1.08 ms, 1,273 particles (the
cut foam's two texture reads are within the noise; the boat alone at 16 kn draws about 60
particles instead of about 360). The animated foam's four layers add six texture reads in
wake-foam pixels only (two per sea pixel as before); not yet measured apart: with other
work on the shared GPU the same frame took 10–45 ms between runs. The hull foam's density
field (a third noise scale, the bow arms) and the trail's large patches: the viewer's VIIC
at 17 kn from the quarter, 1920×1080, second frame with readback, best of four, before /
after 3.9 / 4.7 ms (the GPU about 15 % busy with other work; within its noise, at most
about 0.8 ms).
The hull spray from the classes' generators (`particles.md`, "Hull spray"; unit test
`a_convoy_costs_a_few_sprites_a_ship`, release): the boat at flank about 1,070 sprites (bow,
stern, exhaust), 40 slow ships 1–8 km off 320 more (a few each, the far ones merged), 0.28 ms
of CPU for all 41 hulls.

In the game (stock, the convoy mission at 17:00 from the bridge and in a storm, 1920×1080,
about 3,250 particles, release, CPU ms per frame, best of three runs of 1,200 frames each
on a machine shared with other work): the hull map 1.0–1.4 → 0.02 (built on the GPU,
`hulls-in-water.md`, "On the GPU"), the hull wash and draining decks 1.2–1.6 → 0.09
(`SeaTrack`), the particle build and upload 0.9–1.2 → 0.45 (self-shadow in lanes,
the draw order sorted as distance and index instead of whole particles, the ready-made
groups and working lists kept between frames: `ParticleGroups`, `WashScratch`,
`ParticleBuffers`); the renderer's encode stage 5.9 → 1.9 ms at the bridge and 5.0 → 1.7 ms
in the storm, the main thread's allocations 3,100–3,250 → 2,500–2,650 a frame (the render
stage's 1,570 → 1,040; 5.1 → 2.7 MB a frame). The frame then waits about 4 ms in the
present for the display's 120 Hz. Pictures of the wakes, the bow from close by, a deck
just surfaced and diving, smoke and a sinking ship in a calm sea and a storm were
byte-identical before and after.

**Screenshots**: `cargo run --release -p opensh-render --example effects_shot --
../tools/local/effects` writes wakes (high, low, sunset, bow, stern views, each also
without effects), torpedo tracks (steam vs electric), a hit (water column + explosion) at
0.05–15 s at noon and low sun, smoke (funnel and burning ship) and the busy 1080p frame, and
prints the cost. Checked by eye: white stern wash breaking into patches and a turquoise band
behind it, bow-wave whiskers and side wash, Kelvin waves faint in a 6 m/s sea (no moiré),
the steam torpedo's line visible and the electric one not, a white spray column with an
orange fireball and black smoke, plumes drifting downwind and reddened at a low sun.

**Suggested game mapping** (`opensh` crate, not done here): per `UnitView` of kind `Ship` →
`Wake { kind: Hull, heading, speed, beam/length from the unit's class or model bounds }`;
the player's or an AI `Submarine` → `Hull` when surfaced, else `Submerged { depth: keel
depth }`; `Torpedo` → `Bubbles { visibility: 0.2, strip }` with the class's surface strip
from the data (`EffectsTracker::set_torpedo_classes`, steam types only). Trails from a per-unit ring buffer of positions sampled every ≈ 5 s (ages from sim
time); a stopped unit or one no longer reported frees its trail; a spent torpedo's
(hit, ran out, sank) is kept as a `Bubbles` wake with speed 0 at its end point, fading,
and freed `TORPEDO_TRAIL_LIFETIME` (90 s, *open value*) after the end
(`opensh_present::effects`, `a_spent_torpedo_trail_fades_and_is_freed`). `SimEventKind::TorpedoHit` → `WaterColumn` at the hit position (on the surface) plus
an `Explosion` a few metres up; `Explosion { strength }` → `Explosion` (or `WaterColumn` when
below the surface), strength normalised to a torpedo warhead; the effect is kept with its
start tick and `age = (now − start)` until `duration()`. Funnel `SmokeEmitter`s per ship with
a funnel (position from the model's funnel node or above the hull centre, density from the
engine order), `Fire` while a unit is damaged below about 50 % integrity or sinking. `wind`
from the weather, `time` = sim time in seconds.

**Not yet**: a
simulated world-space foam field that persists and spreads (the frame is stateless),
original effect textures for the explosion masks and the wake streak textures (`notes/content/world/missions-and-misc.md`; one foam frame and the four
particle sprites can be passed in, the viewer passes the foam frame, "Sinking ships" the
smoke, flame and bubbles; the streak textures' shape is followed analytically), per-class
strip widths from the data's wake strips (the renderer derives them from beam and length), lighting by flashes (fires light
the scene, "Sinking ships"),
shadows of ships on smoke and of smoke on the sea, foam memory when a wake's trail is not
supplied (a straight track is drawn), wake foam seen from below, rain/snow particles, bioluminescent or night-lit wakes (the original's wakes are brighter than the boat and
the sea at night: observed in screenshots of the original,
`notes/observed/presentation/environment.md`) and GPU-side particle generation.
