# Particle generators as read: units, links, readings

How OpenSH reads the particle library's generators (`dat-particle-generator.md`, `ParticleGenerator`,
`FastParticleGenerator`, `TrailParticleGenerator`) and the weapons' links to them, and what
each value is taken to mean on screen. Code: `opensh_assets::particle_gen` (typed values),
`opensh_fxdata::data_effects` (links and units), `opensh_render::effects::data_effect` (drawing);
documentation: `documentation/rendering/effects/particles.md`, "Effects from the data".

**Provenance**: inspected as bytes (OpenSH's controller decoder, the inspect tool's `scene
--full --values`), 2026-12-15. `data/Library/particles.dat`: stock 62 effect roots,
112 generators, 195 bitmaps (195 with a material); OAE 116 roots, 160 generators, 213
bitmaps (212 with a material); GWX read the same way (test `real_particle_gen_library_reads`).
`data/Library/*.sim` `amun_DepthCharge`, `data/Library/Shells.sim` `amun_Shell` (node names from
`Shells.dat`), `wpn_Cannon` in the guns' `.sim`, in all three sets; `data/Cfg/EventCamera.cfg`
in all three sets (identical); the packs' `Baza_FX` libraries for `EffectsProximityCtrl`
(13 bodies in OAE, GWX the bow's only; none in stock).

## Generator values

- *Confirmed*: an effect is a node of the library with its generators and every node below
  it (children's `translation` as offsets); a bitmap's `Material` names a material of the
  library or of `data/Library/Materials.dat` whose first texture map is the sprite.
- *Confirmed*: the `OverLife` curves have six `(share, factor)` slots; the keys up to the
  first at share ≥ 1 are the curve, the slots after it are `(1, 1)` padding. Colour lists
  likewise end at the first key at 1.
- *Likely*: sizes, speeds, the emission radius (`EmissionArea[0]`) and the root offsets are in
  model units of 10 m; `EmissionArea[1]` is the cone's half-angle in degrees; `Weight` is a
  share of g (negative: buoyant). Ground: the torpedo explosion's spray, speed 3 ± 2.5 at
  weight 0.8, climbs 45–60 m in these units, the observed column's height
  (`notes/observed/combat/sinking.md`); the gun flame's 0.03 is 0.3 m, a 3 cm flame
  otherwise.
- *Likely*: `GlobalScale` (`LifeScale`, `DensityScale`, `VelocityScale`, `WeightScale`,
  `SizeScale`, `SpinScale`) multiplies the generator's bitmaps' values: the big shell's splash
  carries 0.4 where the 76–203 mm shell's carries 0.15, on the same bitmaps.
- *Likely*: `GlobalScale.Distance` and `GlobalScaleFar.Distance` (the packs) are camera
  distances in the same length unit of 10 m: the near one is 10 in every one of the GWX
  library's 144 generators, the far ones 25–700 (the muzzle flashes and explosions 700, 7 km);
  read as metres the propeller wash (10 → 35) would be gone at 35 m, where the observer saw it
  dense (`notes/observed/presentation/underwater.md`). Read 2026-12-15 from the bytes.
- *Likely*: `Blending` 1 additive, 0 alpha; `Alignement` 2 a sprite lying flat on the sea
  (the one-off rings `twirl_soft_big`, `expl_hallo`, `splash_donut` with rate 0.01 and
  `MaxParticles` 1: one at the start); `GlobalColorScale` an `f32` multiplier.
- *Confirmed*: `VisibleUnderWater` `Under` true sits on `@Depthcharge_explosion`, the charge's
  blast under water.
- *Likely*: a `FastParticleGenerator`'s bitmaps have no `Opacity.OverLife`; their `Color` keys
  are `(share, rgba, f32)` and the third value is the opacity factor at that share (the
  shells' traces: `(0, 1)`, `(0.2, 0.7)`, `(0.2001, 0)`, `(1, 1)`). OpenSH reads it as the
  opacity curve when the bitmap has none (`GenBitmap::colour_opacity`).
- *Confirmed*: one bitmap of OAE's and GWX's `#Oil_spot` stores its `Color` list as bytes the
  decoder leaves raw: 12-byte records of a size word (8; one reads 10), the share (`f32`) and
  the colour (`0xRRGGBBAA`); stock's same list decodes. *Likely* the same keys: the other
  records match the sibling bitmaps' (`0a0a0a`); OpenSH reads them (`raw_colours`).
- *Unknown*: how the original scales the additive halos' brightness (the deck camera's gun
  fire carries halos 20–30 units wide at opacity 0.05–0.7); `RandomMotion`, `InertiaCoef`,
  `LocalMovement`, `SequenceParameters` (not drawn by OpenSH).

## Weapons' links

- *Confirmed*: `amun_DepthCharge` carries `splash`, `bubbles`, `water_explosion`,
  `under_explosion`, `above_explosion` (ids into the library). In every set `DepthCharges.sim`
  links `&KGun_water_splash`, `#dc_bubbles`, `@Depthcharge_deepwater`,
  `@Depthcharge_explosion`, `#Shell_fire_explosion`; the hedgehog's file links
  `@Hedgehog_deepwater`. GWX's `DepthCharges.sim` has no record and no other ship's charge
  file has one but the hedgehog's, so GWX's charges take its links. The bomb files hold the
  aircraft's charges as an `amun_DepthCharge` struct inside the store's record (stock and
  GWX: `&Bullet_water_splash`, `@Depthcharge_deepwater`, `@ref_bomb_explosion`); OpenSH uses
  them only where no ship's record exists (*our rule*: the simulation's charge events carry no
  type).
- *Confirmed*: `amun_Shell` carries `trace`, `splash`, `explosion`, `Detonation`; no size or
  scale. Stock splashes: `&Bullet_water_splash` up to 40 mm, `&Shell_water_explosion` 76–203
  mm, `&Big_Shell_water_explosion` from 356 mm; explosions `@Bulet_spark` or
  `#Shell_fire_explosion`.
- *Confirmed* (2026-12-16, all three sets): `amun_Shell` `Detonation.effect` links the
  library's `@AAGun_explosion` for every `…_AA_shell` (stock and OAE 16 rounds, GWX 18) and
  `@Starshell` for the 88 mm star shell; `Detonation.range` 50000. `@AAGun_explosion`: two
  generators, `RunMode` 0: additive flashes (life 0.1, rate 30, sizes 1.5 and 0.4) and a
  puff (`GlobalScale` life 0.5, velocity 0.2; additive life 2.5, two alpha smoke bitmaps life
  3.5 ± 1, size 1.5, opacity 0.3 and 0.8, at most 7).
- *Confirmed* (2026-12-16): `data/Zones.cfg`'s aircraft zones link `Effect<n>=#plane_damaged,
  <start %>`, `#plane_on_fire`, `#Plane_splinter_explosion` (some commented out), OAE also
  `#plane_smoke`. The sets differ: the least starts are stock damaged 20, on fire 30 (the
  fuel bunker; the engine 20 / 60); OAE smoke 30, damaged 80, on fire 70, splinter 100; GWX
  damaged 40, on fire 60, splinter 70. `#plane_damaged` (stock, GWX): `RunMode` 2, one smoke
  bitmap life 3 ± 1, rate 50, cap 320, size 2, weight −1, opacity 0.8, inertia 0.2,
  `VelocityScale` 0.2; `#plane_on_fire` the same smoke at opacity 1 and an additive flame
  (life 0.2, rate 100, size 1.1) with a halo child (additive size 15, opacity 0.02);
  OAE's versions `RunMode` 1, shorter and fainter. `#Plane_splinter_explosion`: `RunMode` 0,
  three additive flashes (life 0.1, rate 30, sizes 2 / 1.2 / 0.7). Not linked by any data:
  `#Plane_catastrophic_explosion`, `#plane_fuel_explosion`, `#plane_oil_explosion`.
- *Confirmed* (2026-12-16): every aircraft model's fuselage carries a `WaterInteraction`
  (`StopAllParticles` true, `CreateObject` the library's `#Plane_splinter_explosion_on_water`,
  `WorldLink` false, `Depth` 0): all 13 stock aircraft models, OAE 29 of 32, GWX 67 of 69,
  the same id in all. The effect: two splinter-flash generators (`LifeTime` 16, area 0.35 /
  40°) and a child of three alpha spray bitmaps (life 15 × 0.7, sizes 7 / 7 / 15, one each).
- *Confirmed*: the guns' `wpn_Cannon` `Fire.effect`: `$AA_Gun_muzzle_flash`,
  `$MGun_muzzle_flash`, `$Gun_muzzle_flash`, `$Gun_deck_camera_muzzle_flash` (the 88 mm deck
  gun), `$Big_muzzle_flash`.
- *Our reading*: a shell's bore is in its node name (`105mm`, `16Inch`, `5_25Inch` = 5.25 in).
- *Confirmed*: every `amun_Shell` links a `trace`: `@Bulet_trace_Fast` up to 40 mm,
  `@Shell_trace_Fast` from 76 mm (OAE also its 37 mm). Both are one `FastParticleGenerator` bitmap,
  `$cloud_blob_add` (additive), rate 5000, life 0.02 s, colours `ff8040` -> `ffff80`, the
  opacity keys above. Stock size 0.04 (0.4 m); OAE 0.09 with `SizeScale` 2; GWX its own.
  `@Shell_trace` (a trailing generator with `WindCoef` 1, grey: a smoke trace) exists in
  the library but no shell links it in any set.
- *Our reading*: a particle living 0.02 s at rate 5000 behind a round flying hundreds of
  metres a second is a glow along the round's last 0.02 s of path: OpenSH draws it as a
  streak of that length, each point as wide and bright as the keys at that age
  (`ShellTrace`).

## Oil spots on a slick

- *Confirmed*: `#Oil_spot` is a child of `#Burnning_oil` (the burning oil on the sea): a
  `ParticleGenerator` with `LifeTime` 90 s and four flat (`Alignement` 2), alpha-blended
  `$mat_splash_donut` bitmaps (`splash_donut.tga`, 128² 32-bit, white with a soft ring of
  alpha peaking 95 at a quarter of the radius, 0 at the edge), `MaxParticles` 5/4/5/5, life
  60 with `LifeScale` 2 (120 s), rate 2, sizes 8/2.3/9/4 with `SizeScale` 1.5 (stock; packs
  2.5), opacity 0.8 falling to 0 by 0.4–0.8 of life, colour `00000f` (stock; packs
  `0a0a0a`), emission radius 0.7 (packs 0.9). `#Oil_Floating_Spot` (`SizeScale` 0.3) is
  created by the debris' `WaterInteraction` `CreateObject` (`#cab01_Oil_Floating_Spot`,
  `#plane_Oil_Floating_Spot`).
- *Our reading*: the spots are the slick's texture while the ship leaks: OpenSH emits them in
  runs of the generator's life from the ship's position while she is damaged and until
  `OIL_FRESH` after her loss (`documentation/rendering/sinking.md`).

## Event camera and lens drops

- *Confirmed*: `EventCamera.cfg` `[TorpedoImpact]` `ShakeMagnitude=0.02 ShakeFrequency=30
  ShakeDuration=2 BlurIntensity=0.01 BlurDuration=1`, the same in all three sets.
  *Likely*: seconds and hertz; the magnitude an angle in radians, the blur a share of the
  picture's width (Unknown: the original's units).
- *Confirmed*: OAE's `EffectsProximityCtrl` values: `DropletsPerSec` 3 (bow, bullets, hull
  water, the crests' spray), 5 (`DC_WaterImpact`), 8 (`BAZA_Splash_obuz`), 10
  (`DC_WaterExplosion`), 15 (`Torpedo_explosion`); `DropletsMaxDuration` and
  `DropletsSizeScale` 1 throughout. *Likely*: drops a second on the lens, their life in
  seconds and their size factor.
