# Rendering: lightning, rain splashes, lens droplets, cloud transition

The storm's extras on top of the weather (`weather.md`). The data behind them:
`notes/formats/storm.md`. Crates: `opensh_world::storm` (data, the lightning schedule),
`opensh_app::storm` (the game's look: sprites, light, lens wetness), `opensh_render::storm`
(the draws), `opensh::sky::MissionSky::apply_storm` and `thunders` (per frame).

## Lightning

**Schedule** (`LightningData::strike`, a pure function of a seed, the clock and the storm's
strength): the clock is cut into cells of the mean of the data's `MinTime` and `MaxTime`
(15 s); each cell holds at most one strike, offset within the cell so two strikes of
neighbouring cells are `MinTime`…`MaxTime` apart. A full storm strikes in every cell, a
weaker one in that share of the cells. Each strike picks one of the data's `EffectNames`, a
bearing, a distance between `MinDistance` and `MaxDistance` and stands at `Height` (model
unit 10 m: 1.2–1.8 km away, 200 m up). The seed is the mission's start and place
(`sky::storm_seed`), the clock the simulation time: a mission replays the same flashes,
any frame rate or time compression sees the same ones, and the simulation never reads them.
The flashes stand around the player's boat (the camera's place without one), not the
camera.

**Strength** (`opensh_app::storm::storm_strength`): 1 under a full overcast, with or without
rain, in the lightning season; 0 otherwise (twoteam/behaviour_spec_two_team.md 5.7 (A)).
Full overcast: an overcast or storm deck (the mix towards overcast on a broken one) times
a smoothstep of the cover from 0.7 to 0.85 (`LIGHTNING_COVER`, *our choice*: rain raises the
cover to at least 0.85). Season (`lightning_season`, from the mission's start date and the
latitude of its origin, `opensh::sky::MissionSky`): April 1 to October 10, northern
hemisphere only (`LIGHTNING_MONTHS`; the spec's "about April to early October", the 10th
*our reading*).

**Sprites** (`opensh_render::FlashSprite`, drawn by the precipitation pass after the rain):
the effect's three data sprites with their textures, sizes, lives and opacity curves —
the bolt upright and turned to the camera, its `RefPoint` at the strike's height, emitted
as the data has it (`Rate` 10 over `LifeTime` 0.5 s, each living 0.2 s); the sky glow lying
flat under the cloud base over the strike (`FlashFacing::CloudBase`); the water glow flat on
the sea. Added to the HDR picture, seen through half the fog's depth (`FLASH_FOG_SHARE`,
*our choice*: the bolt shines through the rain's haze), hidden by the scene in front (scene
depth). The intensity is the light's track (its value, not a factor: the track starts at the
stored intensity). Bolt radiance: the light's colour × intensity × the sprite's opacity ×
`FLASH_SPRITE_RADIANCE` (20, *our choice*).

The glows are the cloud base and the sea lit softly, not light sources: the data blends their
white textures by alpha × opacity (at most about a fifth) towards the light's colour; we add
them as light (over a dark night the same, and never darkening a bright day deck) at the
light's colour × intensity × opacity × `FLASH_GLOW_RADIANCE` (2.5, *our choice*) × the
texture's alpha, faded out over the outer 65 % of the sprite's radius (`FLASH_GLOW_RIM` 0.35:
the textures' faint rim still drew an outline at night). The sky glow lights only the deck:
none without a cloud map, else × the deck's density and detail at that point (mip 3, the
deck's own `0.7 + 0.6 × detail` shading).

**Light** (`LightningFrame::light` → `WeatherState::flash`): the light's colour × its
intensity track × the sky glow's opacity curve (the flash's envelope) ×
`FLASH_AMBIENT` (0.15, *our choice*) × (range / distance)² beyond the light's range (1 km).
Added to the ambient from above, from below by the sea's albedo, to the fog's light and to
the cloud deck × π × `FLASH_DECK_GAIN` (2, *our choice*: the deck lit from inside).

**Thunder** (`MissionSky::thunders` → `GameAudio::thunder`): each new strike plays the
sound table's sound of its effect (`Particles.P<nn>_<effect>`, all sets) from the bolt
after distance / 343 m/s. A bolt beyond the sound's audible radius is placed at 0.9 of
that radius in its direction (the table's fall-off then makes it a far rumble). Quiet mode
has no audio device: silent.

## Rain splashes

On near upward-facing surfaces in rain (`precip.wgsl` `vs_splash`, *our choice*: the data
has no rain splash). Instance *i* comes back every 0.35 s at a new hashed pixel; the vertex
stage reads the scene depth there and two neighbours, keeps it within 25 m on a surface
facing up (normal y ≥ 0.7: decks, tower tops, the ships near, the sea near the camera),
at least 3 m from the eye (fading in over the next 2 m) and at most 24 px wide on screen,
and draws a 10 cm crown that widens and fades over 0.12 s, lit like the rain. Instances:
6000 × the rain's intensity × `precipitation_density`; strength √intensity. Nothing is
uploaded per frame; splashes need no geometry list, so they fall on any deck in view.

## Lens droplets

Water drops on the lens in the tonemap pass (`tonemap.wgsl` `through_drops`), for the main
view only, not in a room. Two layers of cells half a drop-map tile wide (the map repeated 10 × over the picture's
height, `DROPLET_TILES`, so a drop is about a fortieth of it; the second layer 1.6 × finer);
each cell shows the data's map
(`WaterDroplets.tga`, a tile of packed drops: R, G the shift, A the water) at its own offset through a soft round window about one drop wide, and lives 4–8 s: wets,
holds, runs down (`WaterSpeed` × 0.016 picture heights per second, `RUN_OFF_PER_SPEED`,
*our choice*) and dries. The share of wet cells is the lens's wetness × 0.45 (`LENS_COVER`). Inside a drop the
picture is shifted by the map × `DifractionCoef` of the picture's height and blurred by a
ring of six samples at the data's `MaxBlurMipMap` texel size.

Wetness (`opensh::sky::LensWater`, *our choice*): the rain's intensity in the views through
a lens in the open — the periscopes, the bridge (camera and binoculars), the UZO, the guns'
sights; the outside cameras stay dry (the observed external rain shots show no drops).
A periscope dipped under the sea comes up fully wet and sheds it over 4 s (`LENS_DRY_S`); a
crest rising within 1 m below the lens (`LENS_WAVE_REACH`, *our choice*: a wave washing
over the bridge, a periscope head just clearing the sea) wets it as far as it came near
(1 at the lens), drying the same way. The drops run on the wall clock.

**Spray at the lens** (`effects::particles::lens_spray`, `storm::SprayLens::wetness`): the
particles of each frame's effects that come near the eye wet the lens too, in the views
above (the game hands over a dry lens, wetness 0, so spray can wet it). Per water particle
in view — the bow's thrown droplets (`SpriteLayer::Droplets`) and the spray of water
columns, domes over blasts, shell splashes, the crests in a storm and the hulls
(`SpriteLayer::Spray`; not the white-water sheets lying on the sea) — its opacity × how far
inside its source's reach its nearest edge comes (1 at the eye, 0 at the reach), summed
over the frame per unit of the particle density. The spray's wetness is
`1 − e^(−sum / 2)` (`LENS_SPRAY_FULL`, *our choice*: about two opaque particles at the eye
wet the lens to 0.63), each source's share weighed by its rate, or what is left of earlier
spray drying over the run-off time; the lens shows the larger of it and the rain's or the sea's
wetness. The reach per source (`LensSprayReach`, set once per mission by
`opensh_app::storm::StormLook::lens_reach`) is the packs' `EffectsProximityCtrl`
`DropletsMinimumDistance` (metres, *our reading*) of the effect that stands for it (*our
pairing*): the bow's droplets `BAZA_FX_ShipNoseSplash` (OAE, GWX: 1 m), a water column
`Torpedo_explosion` (OAE 20 m), a dome `DC_WaterExplosion` (OAE 15 m), a shell's splash
`BAZA_Splash_obuz` (OAE 10 m), other spray `water_interaction` (OAE 5 m); without the
entry (stock; GWX but the bow) *our choice*: 1.5, 15, 10, 6 and 4 m. The same entries
give each source's rate (`LensSprayReach::rate`: `DropletsPerSec` over
`LENS_DROPS_PER_S` 3, the bow's and the hulls' rate, *our reference*: OAE's column 15 → 5×,
dome 10 → 3.3×, splash 8 → 2.7×), the run-off time (`dry_s`: the longest
`DropletsMaxDuration`, 1 s in OAE and GWX; else 4 s, `LENS_SPRAY_DRY_S`, *our choice*) and
the drops' size (`drop_scale`: the mean `DropletsSizeScale`, 1 in both packs; the drop map
repeats `DROPLET_TILES` / scale times over the picture). Data effects
(`effects/particles.md`, "Effects from the data") do not wet the lens yet.

## Cloud transition

The sky scene's `CloudsTransitionTextureName` (`Renderer::set_cloud_transition`): the
deck's overcast share no longer changes everywhere at once but sweeps across the sky as a
front. The mask's alpha (a ramp) is laid along the wind over twice the sky scene's far
distance (stock 20 km, OAE 54 km, GWX 60 km) through the eye; a point turns to the heavier
deck when the deck's share passes the mask's value there, with a 6 % soft edge
(`WX_WIPE_EDGE`). The pace is the simulation's deck change (`opensh_sim::weather`, the data
stores none). Without the mask the deck blends as a whole.

## Values

| Constant | Value | Source |
|---|---|---|
| Flash height, distance, interval | 200 m, 1.2–1.8 km, 10–20 s | data (`Flash`) |
| Sprites, lives, curves, light colour, intensity, range, flicker | as stored | data (`notes/formats/storm.md`) |
| `FLASH_SPRITE_RADIANCE`, `FLASH_AMBIENT`, `FLASH_DECK_GAIN` | 20, 0.15, 2 | our choice |
| `FLASH_GLOW_RADIANCE`, `FLASH_GLOW_RIM`, `FLASH_FOG_SHARE`, deck mip | 2.5, 0.35, 0.5, 3 | our choice |
| Storm strength | storm deck share × rain | our choice |
| `SPLASH_PERIOD`, `SPLASH_LIFE`, `SPLASH_NEAR`, `SPLASH_FAR`, `SPLASH_SIZE`, `SPLASH_MAX_PX`, `MAX_SPLASHES` | 0.35 s, 0.12 s, 3 m, 25 m, 0.1 m, 24 px, 6000 | our choice (real drops) |
| `DifractionCoef`, `WaterSpeed`, `MaxBlurMipMap`, drop map | 0.03, 3, 4, `WaterDroplets.tga` | data (`Effects.cfg`) |
| `DROPLET_TILES`, `LENS_COVER`, `RUN_OFF_PER_SPEED`, drop life, `LENS_DRY_S` | 10, 0.45, 0.016, 4–8 s, 4 s | our choice |
| `LENS_WAVE_REACH`, `LENS_SPRAY_FULL`, `LENS_SPRAY_DRY_S` | 1 m, 2, 4 s | our choice |
| Spray reach: bow droplets, column, dome, shell splash, other spray | the packs' `DropletsMinimumDistance` (OAE 1, 20, 15, 10, 5 m; GWX 1 m for the bow); else 1.5, 15, 10, 6, 4 m | data (pairing ours); else our choice |
| Transition mask, span | `CloudsTransition.tga`, 2 × the far distance | data; span our choice |
| `WX_WIPE_EDGE` | 0.06 | our choice |

## Images

`--flash-age <s>` shows the schedule's next flash in front of the camera that far into it
in a headless screenshot. The forced weather builds up at the simulation's rates, so a
storm needs about two simulated hours (`--ticks 150000`):

```
opensh --data ../assets/stock --scenario slice --ticks 150000 --view bridge --start-hour 21 \
  --weather-at "t=0:storm" --flash-age 0.1 --screenshot ../tools/local/rain/storm_bridge_night_flash.png
```

Images (not tracked) in `tools/local/rain/`: the storm at night from the bridge with and
without a flash, by day with a flash, the external camera in a storm, rain at the bridge,
the attack periscope and the UZO. Against the observed rain and storm shots of the
original (external camera, day, `notes/observed/presentation/storm.md`): the same slanted
streaks and grey haze; no drops on the external camera on either side; the original's shots
show no lightning (none was caught), ours strikes only under a full overcast in the
lightning season.

## Cost

`stress_weather_cost` (`cargo test -p opensh-render --release --test it stress_weather_cost
-- --ignored --nocapture`; 1920×1080 over the sea, frame + readback, best of three): the
storm with its splashes 2.33 ms against 2.37–2.41 ms without them (within the noise); with
a lightning flash (bolt and both glows) and drops on the lens 2.42–2.45 ms, about 0.1 ms
more. `frame_bench` `sea-storm` and `rain` (stock, two runs each way) show no change (GPU
2.43–2.84 / 2.55–2.58 ms), but their forced weather is still building up in the measured
20 s, so they hardly load these draws.
