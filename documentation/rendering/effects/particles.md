# Rendering: effects, particles

Part of [effects](README.md) (input types, determinism).

**Particles** (CPU-built billboards, `effects` pass after the forward pass, before exposure
and bloom; at most 16,384, nearest kept; sorted back to front; groups wholly outside the
view are left out before they are lit, see "Lighting"):
- Water column (below strength 1: shells, charges, crashes): ballistic spray (heights
  0.3–1 × H, slower fall for drag; opaque and the white of the data's torpedo explosion
  spray), mist from the collapsing column drifting with the wind, a base-surge ring. The
  spray's hue and the torpedo flash's life come from the particle library at load
  (`SplashLook`, `Renderer::set_splash_look`, read by `opensh_app::splash`): the hue is the
  first colour key of `$torp_great_explosion`'s first bitmap (226, 233, 233 in stock and
  GWX, white in OAE), in linear light scaled so its brightest channel is 0.93, as bright
  as fresh foam (*our fit*: the column reads pure white in daylight); the flash
  lives `$Splash_water`'s bitmap `Life` (0.8 s in all three sets). A set without them
  keeps the stock values.
- *White curtain* (a torpedo's column, strength ≥ 1; `particles::curtain`): a wall of
  white water made of 80 × strength^0.66 particles in groups of four. A soft foot, two
  lengths of spray or droplets and a streaked crown share a launch time, azimuth,
  height (0.66–1.03 H) and slope (0.35–1.55 × `CURTAIN_FLARE` 0.22). Each tier at height
  share u rises as `1 − e^(−t/(0.4 s·(0.5 + 0.7 u)))`. The jets turn vertical around
  `CURTAIN_HOLD` 1.7 s (+0–0.4 s), sag under gravity and lose up to 64 % of their visible
  height as they disperse. They fade by `CURTAIN_GONE` 3.2 s (+0–0.3 s). Mist settles
  towards 0.04 H with a 1.35 s time constant and thins over 3.5 s. The spray takes the
  data's hue with peak albedo `CURTAIN_BRIGHTNESS` 1.6 and no self-shadow. A white additive flash at
  its foot for the data's `$Splash_water` life (0.8 s; brightness 30, 0.35 H wide). *Our
  fit*: low at the hit, a fan above the masts 2 s later, a white wall about
  60 m wide hiding the hull's side at 560 m (233 in sRGB, about the data's spray colour),
  gone 3–4 s after the hit with a low grey haze left. The game's hit is three curtains
  along the hull (`IMPACT_COLUMN` 2.5, about 61 m, and two of 1.5 at ±14 m). Was a
  ballistic column (the drops reaching 61 m in 3.5 s and falling until 8 s), which read
  as grey cloud puffs with the hull showing through.
- Explosion: a 0.25 s additive flash (radiance 400); the *orange ball*: 24 puffs over
  `FIREBALL_RADIUS` 6 m × ∛strength, a white core cooling within 0.15 s, then orange
  (heat `0.5 e^(−t/1.8 s) + 0.5 e^(−t/0.15 s)`, `particles::fireball_heat`, glow 12 ×
  heat^1.5), dark red by 3–4 s, gone by 4–5.5 s; *our fit* to a ship broken by a
  torpedo: orange balls a few metres to a deck
  house across with yellow cores among grey smoke at the break and along the hull, for
  seconds (was 9 m, glow 80 and cooling within a second: a white-yellow ball filling the
  optic); then rising smoke: 96 overlapping black puffs 4–7 m × ∛strength across, each
  turned and swinging on its own slow tones, opacity 0.55, lit orange from below for the
  first half second (*our fit*: 36 puffs of 7–11 m at 0.85 drew round black balloons
  where a burning merchant should show ragged billowing smoke); strength ≥ 0.5 also throws 5 × ∛strength
  burning fragments on ballistic arcs (35–75°, 14–26 m/s × ∛strength). Each flame
  trails along the last 0.12 s of flight with smoke stretched along the arc. On landing
  the flame turns upright, leans with the wind, cools to orange and burns for
  4–10 s where it falls (`particles::fragments`, *our fit* to
  a C2's break). Underwater blast (`particles::underwater_blast`, at the given
  point, never moved to the surface): a 0.3 s muffled glow (2 × the bubble wide, radiance 12; 120 and 3 × read as a sun under water in the escort stills, under water its
  own light is not dimmed as daylight is: `effects.wgsl` splits lit and glow), a gas
  bubble of 4.5 m × ∛strength pulsing with a 0.6 s × ∛strength period and rising
  1.5 m/s for 2.5 periods, then 48 bubble puffs rising 0.6–1.8 m/s and spreading, bursting
  at the sea level (`build_with`'s `sea_level`, the ocean's); over a blast shallower than
  60 m a flat glowing sheet on the sea (half-width (bubble + 1.2 × depth) / 2, radiance
  25 × e^(−depth / 12 m), 0.4 s): the flash seen from above (*guesses*). Dome
  (`particles::dome`): a mound of spray 10 m × ∛strength high and 15 m wide rising in
  0.5 s and slumping by 2.8 s, then white water spreading and fading (e^(−t/5 s)).
  Funnel smoke: from a ship whose engines turn (`UnitView::shaft_share` above 0.02,
  `SMOKE_IDLE_SHARE`), denser with their load: density 0.25 + 0.75 × the share (*ours*; the
  engines, not the hull's speed: a ship working up from rest smokes at once, one drifting
  with her engines stopped does not); a thin wisp after the data's generator (`FunnelSmokeLook`, read by
  `opensh_fxdata::funnel_smoke` from the particle library's `#funnel_smoke`; the default is the
  stock generator's): puffs every 0.12 s (`FUNNEL_INTERVAL`, ours) living the data's life
  (stock 12 s × 0.7 = 8.4 s, ±10 %), born the funnel's width and growing along the data's size
  curve (to about 2.4 ×), their opacity the data's (rate-weighted, × its opacity scale: stock
  0.12) × 2.5 (`FUNNEL_OPACITY_GAIN`: we draw about a tenth of the data's 90 particles a
  second) × the data's opacity curve (peak at 40 % of the life); colour the texture's mean ×
  the colour key at that peak × the colour scale (stock: dark brown, linear 0.042, 0.022,
  0.016). They climb 2.5–3.5 m/s (*our fit*), spread with √age and relax
  from the ship's velocity to the wind in 0.6 s (`FUNNEL_INERTIA_S`; the data's inertia 0),
  `x = x_e + w a + (v − w) τ (1 − e^(−a/τ))`. Fire: with the particle library loaded a
  fire source (a ship's burning zone, burning oil on the sea) plays the data's zone fire
  effect (`#Fire_small`, `#Fire_big`: flames and their smoke, `data_effect::emit_fire`,
  `rendering/sinking.md` "Fire"). Additive layers narrow and cool as they rise,
  leaning along the relative airflow and swaying with a seeded phase. The length
  calculation caps the input width at 10 m so broad glows stay near the deck.
  Without the library the procedural fire uses
  additive flame tongues living 0.9 + 0.08 × size s and rising at 5 + 0.9 × size m/s (a
  big fire's about 3 × its size tall: 20 m for an 8 m hold fire, *our fit* to a
  burning C2), yellow-white over most of their life and orange only at the tip (glow 22,
  `FLAME_GLOW`, *our fit*: yellow-white cores), and a black column
  (`FIRE_SMOKE_LIFE`, 60 s): puffs shoot up (4–6 m/s, decaying over 8 s), then
  keep climbing at 2 m/s (`COLUMN_CLIMB`, *guess*: a buoyant plume; it used to level off
  near 60 m and swell into one opaque ball), widen to about 7 × the fire's size, drift with
  the wind and thin out (`e^(−a/18 s)`, gone over the last quarter of their life). A
  source that went out (`SmokeEmitter::out_for` > 0) makes no new flames or puffs; the
  column already in the air drifts off over its life, thinning `e^(−out/25 s)`. Fires among the effects' smoke
  sources (burning oil on the sea) cast the same point light as a ship's fire
  (`sinking::smoke_lights`, `rendering/sinking.md`) while particles are on (with their
  flames drawn; `EffectsSettings::OFF` leaves the frame unchanged).
- *White-out* (`PointEffectKind::Flash`, `particles::flash_overexposure`): a flash
  overexposes the view by up to `FLASH_EV` 2.8 stops (the tonemap pass's exposure, after
  the auto-exposure) as far as it fills it: the square of the share of the view's height a
  disc of `FLASH_REACH` 45 m × ∛strength round it covers, fading as it leaves the view
  (a wide screen's corner), saturating (`1 − e^(−6 Σ)`); full from 0.2 s to `FLASH_HOLD`
  4 s, gone by `FLASH_GONE` 8 s. For close external views the exposure gain falls to
  18 % as vertical field of view widens from 0.26 to 0.70 radians (*our fit*).
  The effect belongs to the camera. The binoculars or a periscope
  trained on the flash 560 m off turn white (about 2.8 stops), the bridge's wide view
  hardly changes (about 0.1), another camera looking away not at all; indoors none. The
  game starts one with the last secondary blast of a break (`opensh_present::effects`,
  `BREAK_FLASH`: 3.2 s after the break, about 5 s after the hit). *Our fit*: 5 to 10 s after the impact the
  binocular view is overexposed (the sea 96 → 228 in sRGB, the hull's paint 70 → 155, the
  clear sky near white, the black smoke still dark: about 2.5 stops), not at the impact or
  the break, normal again by 18 s.
- *Storm spray* (`effects::spray`; with `particles` and a sea): above `SPRAY_ONSET`
  11 m/s (full at `SPRAY_FULL` 18 m/s; 0.63 at 15 m/s) the wind tears
  white spray off the highest crests within `SPRAY_RANGE` 200 m of the camera and carries
  it downwind: puffs of 0.8–2 m growing to about twice that, thrown up 1.5–3.5 m/s and
  falling under gravity with linear drag. Both axes share a response time of
  0.18–0.4 s. Fine mist approaches 0.8 of wind speed sooner, heavier spray
  approaches 0.55 more slowly. Vertical velocity tends to −g times the response
  time. Spray fades over the first 0.5 m below launch height, stretched along
  its flight, opacity 0.6 × crest × strength, gone within
  `SPRAY_LIFE` 1.8 s. A crest throws from 1.3 standard deviations of the sea's height up,
  fully from 2.1 (about the highest 5 %). Stateless and anchored to the world: the sea is
  cut into 12 m cells on a world lattice (the render origin's world position from the
  ocean, in `f64`), each cell throwing at its own seeded slots every 0.7 s (÷ particle
  density); a slot throws when a crest stood at the cell's point then, read from the sea
  now where that crest has travelled since (downwind at the peak's phase speed,
  `√(g λ/2π)` with λ = 76 σ, 19 `H_s`), so a puff fades in and out
  with its crest and never pops (`a_puff_fades_in_and_out_and_flies_downwind`); the
  camera only picks the cells near enough (`spray_is_anchored_to_the_world_not_the_camera`).
  One read of the sea's displacement per slot (`OceanPass::displacement_at`, no height
  search); shaded in blocks of 4 × 4 cells. *Our fit*: Beaufort 7–8 ("foam blown in
  streaks", "edges of crests break into spindrift", 14–20 m/s, WMO sea-state code); soft
  white over breaking crests at 15 m/s, none at 10 m/s. Cost: within the
  frame-time noise (the storm mission from 40 m at 1920×1080, 3.4–3.5 ms with and
  without). The foam a crest leaves on the sea after it has passed is the lingering foam
  (`rendering/ocean/lingering-foam.md`).
- Lighting: sprite alpha = coverage, sprite grey = density detail; a sphere normal across
  the billboard (wrapped Lambert) for volume; forward scattering (Henyey–Greenstein,
  g = 0.6) for thin spray and mist; per-group **self-shadow**: the coverage of up to 64
  puffs between each puff and the sun (and above it, for the sky) gives a transmittance
  (after "Opacity shadow maps", Kim and Neumann 2001; white spray shadows weakly, black
  smoke strongly; the sums run for eight puffs side by side, each in the same order as
  one at a time, so the compiler vectorises them and the result is the same to the bit);
  **aerial perspective** per group from the CPU atmosphere model
  (`sky::aerial`, same as the ocean's 8 steps). HDR emission makes bloom and the
  auto-exposure react to fire and flashes. **Per view**: a group none of whose sprites
  can reach into the view's frustum (the box round the centres grown by each sprite's
  farthest corner, a rotated square, a streak or a sheet, and by 1 % of the distance for
  the temporal jitter) is not lit, packed or sorted (`particles::group_in_view`, with
  frustum culling on, `CullSettings::frustum`). A group shadows only itself, so the
  groups drawn are lit and ordered exactly as before (test
  `groups_out_of_view_are_left_out_and_the_rest_drawn_as_before`); what the effects are
  does not depend on the view.
- **Soft particles** (T. Lorach, "Soft Particles", NVIDIA 2007): no depth attachment; each
  fragment reads the forward pass's depth (sample 0 with MSAA; stored only when particles
  are drawn), rebuilds the scene distance and fades over 0.35 × size; also fades near the
  camera. Premultiplied alpha with an occlusion share (1 = "over", 0 = additive). With
  motion vectors on (TAA, upscaling, motion blur) the same draw (`vs_motion`, `fs_motion`)
  also writes a particle's own motion where it owns the pixel (coverage ≥ 0.5, its
  velocity known) and each fragment's coverage into the temporal mask, the reactive mask
  by which the temporal pass keeps less history there (`temporal.md`, "Motion vectors",
  6). **Velocity** (`Particle::velocity`, m/s): the bursts (`particles/bursts.rs`) take it
  from the same closed-form path of the age that places each particle
  (`particles::path_velocity`); the other sources leave it unknown (`None`), and those
  particles count as reactive only.
- **World-fixed sheets** (`Particle::sheet`; no effect uses them at present): a quad spanned by `streak` (half-length, `v`) and
  `sheet` (half-height, `u` from the base at `−sheet`), not turned towards the camera at
  all; it fades as the view turns edge-on to it (`edge_fade`, `|n·view|` from 0.4 down to
  0.08).
- **Stretched billboards** (tracers, falling stores, propeller wedges): the quad
  runs along the particle's half-length axis and faces the camera around it, `size` wide;
  on screen it is at least as long as it is wide (`max(|axis| sin θ, size/2)` each way, θ
  between the axis and the line of sight; end-on a round dot). The sprite's `u` runs up
  across the quad, `v` along it. An optional edge-on fade (`Particle::edge_fade`, the
  instance's `streak.w`) lowers the opacity as θ falls below about 35° (not used by
  tracers).
- Sprites: nine procedural 128² layers (puff, spray, flame, bubbles, glow, droplet streak: thin opaque filaments and fine drops in a slim ellipse, drawn stretched along a velocity; three propeller wash layers, bubbles until the data's textures replace them) with mips,
  made at start-up; each can be replaced by data textures
  (`set_effect_sprite`, e.g. the data's shell splash for spray), each drawn by its
  generator's `Blending` (`opensh_fxdata::sinking::data_sprites`: 0 → `SpriteAlpha::Alpha`,
  the texture's alpha is the coverage; 1 → `SpriteAlpha::Luminance`, additive, brightness
  is the coverage). The bubble sprite (blasts,
  torpedo and sinking bubbles, the propeller wash without its generator) is the particle
  library's bubble texture, the propeller wash's three layers its generator's bitmaps
  (`documentation/rendering/propeller-wash.md`); a 32-bit
  TGA keeps its fourth byte as alpha even when its header declares none
  (one data set's bubble texture is such a file and drew as squares before).
  A data effect's bitmap material is looked up in the particle library, then the material
  library, then any library file that holds a textured material of that id (the shared
  `LibraryIndex`): OAE's ring sprite `WaveCircle` (its shell and bullet water splashes) is
  defined only in a further library file, and its bitmaps drew untextured before.

## Effects from the data

The weapons' effects are the particle library's generators where the data links them
(`opensh_fxdata::data_effects`, read once at load):
- **Links**: the depth charges' `amun_DepthCharge` records (`splash`, `bubbles`,
  `water_explosion`, `under_explosion`): the links most ships' records share,
  `DepthCharges.sim` first on a tie, the aircraft's (inside the bomb files) only without any
  (the simulation's charge events carry no type), each shell's `amun_Shell` `splash` and `explosion`
  by the bore in its node name (`105mm`, `16Inch`, `5_25Inch`), each gun's `wpn_Cannon`
  `Fire.effect` by its barrel's bore; a round or gun takes the nearest bore (log distance).
- **Reader** (`opensh_assets::particle_gen`): `ParticleGenerator`, `FastParticleGenerator`
  and `TrailParticleGenerator` bodies as typed values (emission area, life, `GlobalScale`,
  bitmaps with their curves, colours, blending, alignment); an effect is its node and every
  node below it with their offsets; `VisibleUnderWater` `Under` marks an effect seen under
  water; `EffectChoices` and `ScalableParticleEffect` on its nodes and each generator's
  `IsDensityModifierActive` are read with it ("Choices, strength and density" below).
- **Units** (*Likely*): sizes, speeds and the emission radius × 10 m (a model unit), weight a
  share of g, `GlobalScale` multiplied in, colours sRGB × `GlobalColorScale`; a curve ends at
  its first key at the life's end.
- **Drawing** (`opensh_render::effects::data_effect`, `Renderer::set_data_effects`): each
  particle is a seeded function of the effect's age (born by integrating the rate curve,
  thrown along its cone, falling by its weight, drifting by `WindCoef`); `Blending` 1 is
  additive (radiance colour × opacity × `ADDITIVE_RADIANCE` 3, about a sunlit white),
  0 alpha; `Alignement` 2 lies flat on the sea 0.5 m up with a 1 m soft-depth reach; an
  under-water effect keeps no particle above the sea. The textures go to 40 sprite layers
  after the 9 procedural ones (`SpriteLayer::Data`); a bitmap without one uses the puff
  (alpha) or glow (additive) layer.
- **Uses**: `PointEffectKind::Data(id)` (the depth charge's blast at its depth at once, the
  sea's answer on the surface when the shock arrives, its full size down to 40 m, 0.4 of
  it at 90 m, none deeper; a launched charge's splash and bubbles: `opensh_fxdata::charge_bursts`)
  and the combat frame's `Burst::effect` / `MuzzleFlash::effect` (shell splashes and hits,
  gun fire turned along the barrel; the muzzle keeps its point light; flak bursts their
  round's `Detonation` effect). A burst lives its effect's duration (its generators' lives plus their
  particles', at most 60 s). Without the data's effects (no library, no links) OpenSH's own
  procedural effects stay.
- **Cost**: a charge at 10–30 m 158–169 particles against 132–140 of our own, a gun action
  63 against 172; the frame (RTX 4090, 1280×720) 1.8–2.0 ms against 1.7 ms.
- *Seen*: the deck camera's gun fire is a large star glare for about a second (its halo
  bitmaps are 20–30 units wide); the 76–203 mm shells' splash is small (about 8 m wide,
  3 m high), as the data has it.

### Choices, strength and density

- **Choices** (`EffectChoices`, *data*: stock 9, OAE 14, GWX 13, all in the particle
  library): `Water.Under`, `Water.Height` and the `Water.Alternative` link. With `Under` an
  effect below `Height` is replaced by the alternative at the same point; without it, one
  above. An empty link plays nothing. `Height` is in the data's 10 m unit (0 or 5, so the
  sea or 50 m; *our reading*, as the node offsets). On the effect's root the choice swaps
  the whole effect (`DataEffect::root_choice`); on a node below it, that node's generators
  drop out and its alternative plays at the node (OAE's and GWX's crewmen parts of the
  splinter and oil effects and OAE's `#distress_Flare`: none above 50 m). In all three
  sets the zone effects' splinter blasts (`#Splinter_explosion`,
  `#Small_splinter_explosion`, the crewmen ones, OAE's and GWX's
  `@ref_secondary_bomb_explosion`) play `@Depthcharge_explosion` under the sea, and the
  fires (`#Fire_small`, `#Fire_big`) play nothing under it; the data's `#Dust_underwater`
  links `#Ship_Collision` above it (OpenSH plays neither). The loader registers the
  alternatives after the other effects (with the launchers' links), so the effects before
  them keep their places and sprite slots; an alternative that draws nothing plays
  nothing. The renderer chooses where a point effect stands, measuring from the sea level
  it is given (the render frame's zero without one): `data_effect::emit`, at most
  `MAX_CHOICE_HOPS` 3 swaps in a row (*ours*). A burst stands where it started; an effect
  carried by its ship takes the ship's height of the frame (*ours*), so a zone's blast
  right at the waterline can switch between itself and its alternative as the ship
  heaves. The ships' fires do
  not choose: the simulation puts a fire out under water.
- **Strength** (`ScalableParticleEffect`, *data*: stock 6, OAE 7, GWX 13: the fires and
  their smoke, the funnel smokes, `@helix_bubbles`, OAE's `#White_smoke`; no explosion
  carries one): `EmissionArea`, `GlobalScale` (life, density, velocity, weight, size, spin),
  `Scale` and the `MoveTo` link, read onto each generator at or below its node (the nearest
  record above a generator wins; `DataEmitter::scaling`). For a source value `v` the
  scale is `k = clamp(v × Scale, 0, 1)` (*reference*: the record holds no offset);
  each value becomes `own × (1 − k) + own × factor × k`, the emission disc and cone blend
  towards the record's, and the generator moves `k ×` the `MoveTo` node's own offset from
  its parent (*our reading*: stock's smokes link a node 2.8 m above the small smoke;
  the packs link none). No source, or a source that is gone, leaves the data's values
  (`DataEmitter::scaled`). OpenSH's effects hand no source value yet: the fires keep their
  generators' own values (*ours*: at full scale the packs' big smoke would be four times as
  wide and its flames eight times as fast, far from the observed fires), and the
  procedural explosions keep their own cube-root sizing.
- **Density**: the graphics particle-density setting thins only the generators the data
  flags (`IsDensityModifierActive`; *data*: false on stock's 19 halos, flashes and flat
  deep-water patches and on OAE's `$Splash_water` and `#distress_Flare`), in the point
  effects, the fires and the trails alike (`DataBitmap::full_density`,
  `DataBitmap::density`). A generator without the flag is thinned (*guess*). OpenSH's own
  procedural effects are all thinned.
- **Near view**: nothing is hidden near the camera. The data carries no distance for it:
  the data set's notes name a `[VIDEO]` switch `HideParticlesNearView` (the own boat's
  spray near the view) without one, and no configuration file of the three sets has it.
- **Lives** (the fxdata real-data test `real_data_effects_torpedo_lives_against_procedural`
  prints them): the torpedo's water explosion (`@ref_torp_great_explosion`) runs its
  generators once (`RunMode` 0, lives 5–15 s); its standing column's last particles are gone
  8.5 s after the hit (stock, GWX) or 12.5 s (OAE), its flat deep-water patch after 30 s;
  the above-water blast (`@ref_bomb_explosion`) is a 2.8 s halo. OpenSH's procedural
  curtain (gone by 3.2–4 s) and fireball (4–5.5 s) keep their lives, fitted to the
  observed hit.

### Flak

A time-fused round bursting in the air (the simulation's `ShellBurst { air: true }`) plays
its round's `amun_Shell` `Detonation.effect` (every set's anti-aircraft shells link
`@AAGun_explosion`: an additive flash and a smoke puff), by the bore nearest the round's
(`WeaponEffects::flak_burst`); at a bore with more than one link (the 88 mm's flak and star
shell) the one most rounds share. Without a link OpenSH's procedural burst stays.

### Aircraft

`opensh_fxdata::air_effects` (read at load with the weapons' effects; the library's `#plane` effects):
- **Damage trails**: `Zones.cfg`'s zones link the library's `#plane…` effects with the
  damage share they start at; the simulation keeps one health per aircraft, so each effect
  starts at the least damage any zone gives it (*our reading*), and an aircraft shows the
  trail starting last at or below its damage (1 − health; a falling aircraft the last).
  Effects whose generators keep running (`RunMode` 1 or 2: `#plane_damaged`, OAE's
  `#plane_smoke`, `#plane_on_fire`) are trails, drawn along the aircraft's path with the
  shared `data_effect::emit_along` (each puff left where the aircraft was at its birth);
  one with additive bitmaps burns (the trail keeps its point light). Below the first start
  no trail.
- **Splinter burst**: the one-off effect among the links (`#Plane_splinter_explosion`)
  bursts once where the aircraft is when its health falls past its share
  (`AircraftDamaged`, `AircraftDestroyed`).
- **Crash**: each aircraft model's `WaterInteraction` creates a library effect when the
  fuselage meets the sea; every model's own link is read (`AircraftEffects::crash_for`, by the
  unit's model path). Stock's 13 models all link `#Plane_splinter_explosion_on_water`; OAE's
  32 models: 22 link it, 10 link none; GWX's 69: 66 link a crash effect, most the same one,
  a few `#sink_bubbles`, 3 none. A model without a link keeps OpenSH's procedural crash; the first
  link found is the fallback for a model that was not read. The crash (`AircraftCrashed`)
  plays it in place of OpenSH's procedural column and fireball; the flash keeps its light.
- Without the links (no `Zones.cfg` links, no library) OpenSH's procedural smoke trail,
  flames and crash stay.

## Hull spray

Every spray generator a ship or boat class's `.val` carries (`FastParticleGenerator`s) is drawn as the data has it,
for every surface hull, not only the nearest (`opensh_render::effects::hull_spray`):
- **Reading** (`opensh_fxdata::ship_spray::HullSprayBook`, a class when its first unit is seen;
  `Renderer::set_hull_sprays`, again whenever a class is added): each generator's node
  (model frame, the waterline lift taken off), its bitmaps as the data effects read them
  (`opensh_fxdata::data_effects::data_bitmap`: sizes and speeds × 10 m, rates, curves,
  colours), its `SpeedDirection` with its length (*our reading*: a short direction throws
  slowly; the bow's 0.3 sideways at 0.9 × 10 m/s gives the target 3–4 m reach), the
  emission radius × 10 m and cone, `LifeTime` (the rate curve's period), `Wind.LocalWind`
  in m/s in the model frame (*Likely*: as the world's wind it adds to; in the particles'
  10 m unit the merchants' bow spray rose 12 m and streamed 30 m aft, and the boats' port
  and starboard bow generators, 0.4 up on one only, threw lopsided), the speed window (`FastGenSpeedControl` `Min`/`Max` in
  10 m/s, `MinParameters`: velocity, weight, size, opacity, life, density and `LocalWind`
  at `Min`, rising linearly to the generator's own at `Max`; none outside) and the height
  window (`FastGenHeightControl` × 10 m, the node's height over the sea now, soft over
  0.3 m; the node rides over the hull's mean waterline and follows a hull that lies more
  than 0.5 m below it, `BowSpray::attitude`: a diving boat's bow generators stop once the
  stem is about 3 m under, the tower still out). A bitmap's material is looked up in the `.val`, then the material library,
  then any library file that holds a textured material of that id
  (`LibraryIndex::material_file`: the packs' boats name materials of their effect
  libraries; unresolved, their stems drew untextured, opaque discs). Up to 24 textures
  (`SpriteLayer::Hull`, layers 49–72, lit like spray: sky light from all round).
- **Parts**: the bow group (the foremost generator ahead of the origin and those by it,
  as `bow_spray` picks it) continuous within its window, the sea slam (`bow_bursts`) only
  on top; a boat's exhaust (bitmaps whose texture is named `…Exhaust…`; the packs' boats,
  stock has none) only while its diesels run: the player's as the boat says, another
  boat's while surfaced and under way; the rest at the stern (the churn: `twirl_soft`, a
  low bright mound). Bow and stern spray only with the sea drawn and the hull surfaced; the
  procedural stem drops of the hull wash stay off for a class with generators.
- **Particles**: seeded, stateless functions of time: births on each bitmap's rate lattice
  (kept by density × the rate curve over `LifeTime`), born at the node where the hull was
  then, thrown along the direction (turned in its cone) at the speed × the speed curve,
  falling by weight × g × the weight curve (six steps), drifting with the local wind and
  `WindCoef` × the world's wind; a bitmap that moves with the hull (`LocalMovement`: the
  bow's and stern's white water) takes 0.025 of the world's wind (`LOCAL_WIND`, *our fit*:
  a 10 m/s wind leans it about half a metre, never lays it out to the lee side) and falls
  behind by 0.8 of the hull's run (`LOCAL_LAG`, *our fit*: the bow's band runs from the
  stem aft along the fore body), the rest (the exhaust) is left in the air and carried by
  the whole wind; the bow's drops fly at `u^1.5` of the sheet's throw (`BREAKUP`, *our
  fit*: a band dense at the hull thinning out to single drops at the sheet's 3–4 m reach,
  not a thin white line) and their throw counts from the waterline's edge as the hull
  widens behind the stem (`hullwater::half_breadth` + 0.15 m, *our reading*: the hull
  pushes its bow water aside, so the spray runs along both sides of the fore body, never
  under the casing); white water lies on the sea, never under it (*our reading*); size,
  opacity and colour from their curves, every size × 0.5 (`SIZE_FIT`, *our fit*, the same
  for every class), the white water's colour the wake colour's hue at a quarter of its darkness
  (`white_water`, `WAKE_TINT`) and lit by the light's brightness only (`effects.wgsl`:
  the foam on the sea takes its hue from the same colour, so spray and foam are one
  colour; lit by the blue sky the spray stood blue-white over cream foam), the
  exhaust at 0.3 of the data's opacity (`EXHAUST_OPACITY`, both *our fit*); random
  rotation on unstretched sprites.
- **Bow fringe**. The rising edge of the spray starts with speed estimated from
  the bow wave height (`√(2gh)`) and the slope of the sea ahead times headway.
  A turn shifts lift towards the advancing bow using the same `bow_sweep` as
  the wash. Faster drops are finer. A ballistic arc above the local surface
  supplies height and streak direction where it rises above the generator's
  path. The data's bitmap, speed and height gates and rate curves still apply.
  The launch point stays at or below the local surface when the stem rises clear.
  The bitmap's size sets the length of a patch along the flow past the hull.
  Flying drops are narrow. On landing the streak levels out, thins with age and
  fades. Motion vectors use the hull velocity plus the flow relative to the bow.
  The separate impact fans break into filaments and beads using the droplet
  texture over the spray bitmap. At a distance the shader blends the filament
  mask to its mean coverage. A stretched sprite's projected axis is calculated
  before orienting the texture, so its minimum width holds from either side.
- **Distance LOD**: the lattice keeps a fixed count per part near (bow 1,000, stern 300,
  exhaust 70 sprites a bitmap within 50 m) and halves by octaves with the distance, the odd slots of
  each octave fading out over it (no popping); a merged sprite grows (up to 6 × wider) and
  thickens as `1 − (1 − α)^(m/g²)`, so the spot keeps its brightness; at least 2 sprites a
  part, at least 2 px wide (opacity conserved), out to 12 km, 64 hulls. A slow merchant
  keeps a bright spot at its stem and stern at convoy distances.
- **Cost**: the boat at flank about 2,060 sprites (bow, stern, exhaust), a convoy of 40
  ships at 1–8 km 320 more; 0.33 ms of CPU for the 41 hulls (release build).

## Damage zone effects

The non-fire `Effect<n>=#name, percent` lines of `Zones.cfg` (splinter blasts, oil traces,
bubbles; smoke and flares in OAE) are registered with the weapons' effects
(`DataEffectSet::zone_effects`, `opensh_fxdata::data_effects::zone_effect_names`). On a
`ZoneEffect` event the effects tracker plays the effect as a point effect (`PointEffectKind::Data`)
at the zone, placed each frame from the ship's pose, for the effect's duration; a later line
of the same zone ends the earlier one. See `simulation/fires.md`, "Named effects".


### Cargo explosions

`zone_effect_names` also registers the set's `[Global Params]` `AmmoExplosion` and
`FuelExplosion` names (stock and OAE both; GWX has no fuel line). On a
`CargoExplosionEffect` event the tracker plays that effect as a point effect
(`PointEffectKind::Data`) at the zone's centre in the mission frame (it does not ride the hull:
the blast is short), once at its library size, unscaled (the zone's size sets the blast's
strength and reach in the simulation, not the picture). An unknown name
is logged once and skipped. Ship fires are drawn from the snapshot's fire spots, one per
zone, each at a random spot on the top of the zone's box and sized by the damage level only
(the box's size scales neither the fire nor its smoke), so a repeated `FireStarted` with a new kind replaces the zone's fire without a second
one.

Follow-on effects (`EffectLauncher` records that start a linked effect after a delay): `follow-on-effects.md`.
