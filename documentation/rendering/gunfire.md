# Rendering: gunfire and air combat

## Gunfire and air combat

Module `combat` (`opensh-render/src/combat.rs`): muzzle flashes, tracers, shell splashes,
flak bursts, hits, falling bombs and depth charges, propeller discs, smoking aircraft and
crashes into the sea. Stateless like "Sinking ships": every event carries the clock time it
began and each particle is a closed-form function of its age and seeded numbers.

```rust
renderer.set_combat(Some(&CombatFrame {
    time, wind,                       // the effects clock (sim seconds), wind at 10 m
    flashes: &[MuzzleFlash { position, direction, fired, calibre, seed }],
    shells:  &[ShellVisual { origin, end, fired, impact, calibre, tracer, seed, trace }],
    bursts:  &[Burst { kind: Splash | Flak | Hit, position, time, size, seed }],
    stores:  &[FallingStore { kind: Bomb | DepthCharge, position, velocity, length, diameter }],
    props:   &[PropDisc { hub, axis, radius, strength }],
    trails:  &[SmokeTrail { position, velocity, size, density, burning, falling, seed }],
    crashes: &[Crash { position, time, size, seed }],
}));
```

| Effect | How |
|--------|-----|
| Muzzle flash | 25 ms flash (a glow and a stretched jet along the barrel, radiance up to 300, so bloom and the exposure react) and 5 powder-smoke puffs thrown forward, drifting with the wind (7 s). Scaled by `calibre / 0.088`. A point light (900 s² at the start, decaying in 25 ms) lights hulls, sea and smoke at night. |
| Tracer | Only for `tracer` shells: a stretched streak (50 ms of flight, 2-40 m) with a bright head on the ballistic path through `origin` and `end` (constant horizontal speed, gravity bending it), red-orange, min. 2 px wide at any distance, and a thin 1 s smoke trail of puffs every 60 ms. Non-tracer shells draw nothing; the sim's `guns.shells` fired/impact ticks give `fired`/`impact`. |
| Splash | The library's shell splash (`water_column`, spray, mist, base surge) with strength `(size/0.1)^3.6` clamped to 8: about 15 m high for 8.8 cm, 3 m for 2 cm, 36 m at most for a bomb or depth charge (*guess*). Position on the sea surface. 12 s (shorter when small). |
| Flak burst | 7 black puffs expanding for 0.15 s to a radius `6 m·√(size/0.088)` (2-10 m), 14 s, drifting up and with the wind, a 20 ms orange flash and a light (4000, decaying). |
| Hit | A flash, 6 ballistic sparks (short streaks), 3 dark smoke puffs, 4 s, with a short light. |
| Falling store | A dark streak along the velocity (`length` × `diameter`), lit like a particle; `FallingStore::pose()` gives the model transform for a game that draws the real model instead (then leave the store out). |
| Propeller disc | 10 radial wedges (stretched, soft) making a translucent disc; the wedge width follows how face-on the disc is, so it thins to a line edge-on. |
| Smoking aircraft | Puffs every 0.1 s placed where the aircraft was (`falling`: free fall, so the trail curves), grey when only smoking, black when `burning` or falling; flames and a flickering light when burning. |
| Crash | Water column (about half the span high), a fireball and black smoke (library explosion at `(size/30)^3`), burning fuel on the water for 45 s (flames, a smoke column, a light, a brief blast light). 60 s. |
| Searchlight | `CombatFrame::beams` (`SearchBeam`: lamp, direction, reach; the sim sweeps it, `simulation/searchlights.md` "Searchlights"): at the lamp a white core (6 px, at least 1.2 m) and a soft halo 0.12 rad across (`LAMP_HALO`, radiance `LAMP_GLOW`), brighter as the beam faces the camera and drawn 20 m from the eye at that angular size so the sea in front of a low lamp does not cut it (`LAMP_HALO_NEAR`; observed: a bright white disc about 130 px across at about 2 km), stretched glows along the beam (`BEAM_PIECES`) widening with its spread and fading with distance, ending on the sea (or at the reach), and a point light where it falls. At most the 16 nearest (`MAX_BEAMS`). The halo is *fitted*, the rest *guesses*. |
| Star shell | `CombatFrame::star_shells` (`StarShell`: position, `burn` 0 rising .. 1 burning; the game sets them from the simulation's flares, `opensh_present::combat`: rising 5 s from 20 m to the burst height, then a 1.5 s swell): rising, a small greenish-white dot with a faint glow; burning, a large soft neutral-white disc 0.2 rad across (`STAR_HALO`) whose middle is not blown out (`STAR_GLOW`) and a point light (`STAR_LIGHT`) that lights the sea and hulls under it. No smoke, no flash. At most the 8 nearest (`MAX_STAR_SHELLS`). Observed (`notes/observed/combat/night-escorts.md`); sizes and radiances *fitted* to the screenshots. |

Additive API only: `EffectsFrame`, `ShipsFrame` and `FrameDesc` are unchanged. A frame with no
combat, an empty one, `set_combat(None)` or `EffectsSettings::OFF` is byte-identical to a
frame without it (`gpu_combat_empty_and_off_leave_frames_unchanged`). Caps (nearest to the
camera kept): 64 flashes, 128 shells, 128 bursts, 64 stores, 32 props, 16 trails, 8 crashes;
`particle_density` scales counts. Particles share the effects pass (16,384 in all). Light
list: flashes, flak, hits, burning aircraft and crash fires join the ship fires' point
lights, which stay limited to the 8 nearest the camera (`MAX_SHIP_LIGHTS`), so a flash only
lights the scene while it is among them.

Renderer changes behind it: a stretched billboard (`ParticleRaw::streak`, a half-length
vector; the quad runs along it, `size` is the width, end-on it stays a dot), a smooth
`Glow` sprite layer (5th) and `EffectSprite::Glow`. Data: the viewer's `--gunfire` resolves
`amun_Shell.trace/splash/explosion` (`Shells.sim`) and `wpn_Cannon.Fire.effect`
(`GUNS_SUB.sim`) to particle-library effects and their materials' textures (stock: the
tracer effect uses `cloud_blob_add` (additive blob), the shell splashes `cloud_w_small_spots`
and `twirl_soft_big`, the big shells `splash_vert`, bullets `parapluie`, the muzzle flash
`Fire_add` and `blured_spikey_star_add`, explosions `Fire_add`, `expl_hallo_add`,
`explosion` (512²)). Handed to the renderer: `Spray` from the shell splash and `Glow` from
the trace blob (`set_effect_sprite`, once at load). The flash's star and fire textures, the
explosion textures and the particle generators' own timings are not used yet; the values
above are stand-ins (marked *guess* in the code).

**Game hook** (per frame): `time` = sim time, `wind` from the weather. `GunFired` ->
`MuzzleFlash` (`calibre` from the gun's data) for the next 7 s. The simulation's firing
point is the unit's centre raised a few metres, so before building the frame
`CombatTracker::place_flashes` moves each new flash once to the muzzle of its gun's posed
barrel and along its bore (`World::muzzle`, `rendering/moving-parts.md`, "Gun mounts":
the deck gun's flash at its barrel tip on the casing, the flak's at theirs, a ship's turret
barrels in turn); placed once, its smoke stays where the shot was fired. A unit without a
rigged gun (aircraft, a model not loaded) keeps the simulation's point and the direction
to the target. Land sites fire the same way: `LandGunFired { site, gun, .. }` starts a
flash (the calibre from the site's gun: its bore, else its name and role) that
`place_flashes` moves to the muzzle of the site's posed gun (`World::site_muzzle`); the
tracker keys flashes and rounds by `Shooter` (a unit or a site) and mount. A drawn round
starts at its shot's placed muzzle; `state.land.shells` are drawn as the ships' rounds
(from the site to where they fall, light flak with tracers). Each of `state.guns.shells` still in flight (`fired` <= now <
`impact`) -> `ShellVisual` with `tracer = true` for light flak (every 3rd round) and false
for the deck gun. `ShellHit` -> `Burst::Hit` on a hull or aircraft; a miss on the sea ->
`Burst::Splash` at the sea surface (add the wave height) at the impact time; `ShellBurst {
air: true }` -> `Burst::Flak`. `StoreReleased`..`StoreHit` and `state.air.stores_in_air` ->
`FallingStore` (the store lands: a `Splash` with the store's diameter, or its explosion);
`AircraftDestroyed` -> a `SmokeTrail { burning, falling }` until `AircraftCrashed` -> `Crash`
at the sea position. Flying aircraft: `PropDisc` per engine from the model's propeller nodes.
Keep each burst, flash and crash until its life (`FLASH_LIFE`, `SPLASH_LIFE`, `FLAK_LIFE`,
`HIT_LIFE`, `CRASH_LIFE`) is over. Call `set_effect_sprite` for `Spray` and `Glow` once
with the data textures.

**Cost** (`stress_render_combat_cost`, RTX 4090, 1920x1080, release, MSAA 4x): 30 recent
flashes, 24 tracers, 12 splashes, 12 flak bursts, a stick of 4 bombs, 4 propeller discs, a
burning falling aircraft and a crash = 916 particles: frame + readback 2.19 -> 2.46 ms
(+0.27 ms), CPU record 21 -> 271 us.

**Viewer**: `--gunfire` (with `--ocean`, `--look-at=x,y,z` to aim the orbit, `--time` to scrub
the 30 s script in `gunfire.rs`: the deck gun every 4 s at a target 1.5 km off, light flak
at a patrol aircraft that is hit at 17 s, burns, falls and crashes, and a bomber's stick
at 5.6 s). Screenshots in `tools/local/gunfire/` (`flash.png` the deck gun firing,
`tracers.png`, `plane.png` flak bursts around a tracer, `splash_col.png` two shell splashes,
`crash.png` the fireball and splash of the crash). The viewer has no aircraft model: only the
effects are drawn at the aircraft.

**Data sprites** (`opensh_fxdata::combat_sprites`): `load_sprites(&vfs, &mut cache)` finds the
data textures of the shells' and guns' linked effects (splash for the spray, trace for the
glow) as `Vec<DataSprite>`; `opensh_fxdata::sinking::apply_sprites(&mut renderer, &sprites)`
hands them over once. The viewer and the game both use them.

**Data effects**: with the particle library's effects (`effects/particles.md`, "Effects
from the data") the guns' flashes draw their `wpn_Cannon` `Fire.effect` (flame, smoke and
halo bitmaps, turned along the barrel; the point light stays ours) and the shells' splashes
and hits their `amun_Shell` `splash` and `explosion`; flak keeps OpenSH's burst. The viewer's
`--gunfire` uses them; `--own-effects` draws OpenSH's own for comparison.

**Shell traces**: every round in flight draws its `amun_Shell` `trace` when the data links one
(`ShellVisual::trace`, a `ShellTrace` from `ShellTrace::from_effect`; `ShellEffects::trace`
in `opensh_fxdata::data_effects`), the tracer otherwise. Every set links one to every shell:
the heavy shells (37/76 mm and up) a wider glow than the light ones. The data's trace is a
fast additive generator whose particles live 0.02 s: the trace is the round's last 0.02 s of
flight, `TRACE_POINTS` (6) streaks along the path, each as wide and as bright (colour ×
opacity key × additive gain) as the generator's size and opacity keys at that point of the
particle's life (head first). Stock: 0.37 m at the head down to 0.03 m, orange-yellow
(`ff8040` -> `ffff80`), with the opacity keys' gap leaving a dark stretch behind the head;
OAE (`SizeScale` 2) about 4x wider. Drawn at least a pixel wide, its light spread to keep
the same energy far away. Costs one streak per point (6 particles a round; no measurable
frame time in the viewer). The deck gun's rounds of the viewer's `--gunfire` script draw
it; `--own-effects` leaves it out.

**Shock ring** (`combat::shock_ring`): a burst at or near the sea throws a pale ring flat on
the sea, racing out and gone within about a second. The data has none for the bombs and
charges: their links (`amun_DepthCharge` `water_explosion`: `@Depthcharge_deepwater` in stock
and OAE, `@Hedgehog_deepwater` in GWX; the bombs' `$bomb_explosion` and `$bomb_halo`) lie
flat on the sea (`Alignement` 2) only as white patches (`expl_hallo.tga` 15 m and two
`twirl_soft_big.tga` 7 m, swelling to 1.8x over 15 s), which the data path draws already;
the only ring bitmap, OAE's `WaveCircle` (a 36-frame 6x6 sequence growing 1-3x over 2.5 s),
belongs to its shell and bullet splashes (`&Shell_water_explosion`,
`&Bullet_water_splash_deep`), not to a bomb or charge. So the ring is OpenSH's own, every
value *ours*: radius `RING_REACH` 40 m x scale x (1 - e^(-t/0.3 s)), band 0.12 x radius +
0.8 m x scale wide, opacity 0.55 rising within 0.04 s and falling as (1 - t/1.2 s)^2, gone
at `RING_LIFE` 1.2 s; the white of churned water (albedo 0.8), lit like the spray. Drawn
as `RING_PIECES` (32, at least 12 at low density) flat sheets of the puff sprite round the
circle, each 2.6x the spacing long so they read as one band, 0.5 m above the sea like the
data's flat sprites: one group of 32 particles, no pass or shader of its own. Scale: 1 for
a torpedo warhead's charge. `PointEffectKind::ShockRing` takes strength^(1/3) (a bomb's
0.25: 0.63, about 25 m); in the combat frame a `BurstKind::Splash` of size `RING_MIN_SIZE`
0.25 m and up (bombs and charges, and the 280 mm and heavier shells) lays one at its
splash, scale 2.1 x size (0.3 to 1). Viewer: `--demo --ocean --gunfire --look-at=40,0,-60
--distance 120 --pitch 25 --time 12.6` shows the four rings of the bomber's stick.

**Started by the game** (the presenter's events, `opensh_present::effects`): a bomb striking a
hull (`StoreHit`) lays one on the sea beneath it at `BOMB_STRENGTH`; a depth charge going off
at or above `COLUMN_DEPTH` (`opensh_fxdata::charge_bursts::depth_charge_bursts`, with or
without the data's effects) lays one on the sea above it at `DEPTH_CHARGE_STRENGTH` 0.5
(*ours*), delayed like the dome, 0.1 s + depth / 150 m/s. A missed bomb goes off in the
simulation as a shallow charge, so it rings through the charge path; a bomb that strikes a
hull explodes there and is no charge, so no store gets two rings.

**Not yet**: the flak and aircraft effects of the
library, bullet splashes as short streaks, shadows of the smoke, sinking aircraft wreckage, a muzzle flash lighting the gun's own model (only the point
light), and more than 8 simultaneous lights.

**Tracer colours by nation**: no set's data has them. The only tracer-like data is the shells'
`trace` link, two effects per set (`Shell_trace_Fast` for the shell records, `Bulet_trace_Fast`
for the rest), identical in structure across nations; no gun, ammo or sim record carries a
colour or per-nation texture. A round with a linked trace draws that (above); `TRACER_COLOR`
only serves rounds with no link (flak, the viewer's `--own-effects`).
