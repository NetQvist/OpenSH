# Rendering: storm colours, distant rain, lightning, splashes, lens droplets, cloud transition

The storm's extras on top of the weather (`weather.md`). Crates: `opensh_world::storm` (data, the lightning schedule),
`opensh_app::storm` (the game's look: sprites, light, lens wetness), `opensh_render::storm`
(the draws), `opensh::sky::MissionSky::apply_storm` and `thunders` (per frame).

## Storm colours

The data's colour tables have one overcast set for a dry grey day and a storm alike. Its
haze (`FogColor`) at noon is dark in stock (84, 97, 107) and GWX (62, 72, 80) and pale in
OAE (179, 204, 208). `opensh_app::storm_look::storm_colors` darkens a pale set with the rain:
the haze is held to linear luminance 0.3 (about sRGB 149) under a dry overcast and falls,
evenly in stops, to at most 0.11 (about sRGB 94) in heavy rain, turning greyer as it does; the clouds, water,
foam and ambient colours fall by the same factor, so the sea keeps its relation to the
horizon. A set at least that dark is shown as stored by day. *Our choice*.

**Rainy night** (`rain_night`, in from the sun 2° above to 6° below the horizon, by the
rain): the sky, cloud, ambient, foam and sea colours keep at most a saturation of 0.35 at
the same brightness, and the sea colours at most 0.45 of the haze's luminance: a dark slate
sea under a lighter slate sky. The near sea takes no night gain in rain (`ocean.wgsl`
`NIGHT_SEA_GAIN`) and loses 0.6 of its tint (`NIGHT_RAIN_GREY`). *Our choice*, after an agent
playing the original with OAE on a rainy night; the night tables' near-pure blues drew a navy
sea brighter than its sky.

Used by `MissionSky::apply` for the sky and the water look alike.

**Rain shafts** (`weather.wgsl` `wx_storm_light`): the light under the deck follows the
cloud map where the rain along the view ray fell from, at 3.2 km or the cloud base, whichever
is nearer. The map is read at a repeat of about 13 km in every set (a whole number of
repeats of the data's tile, which is 63 km in OAE), so the shafts have one size.

Fog in front of a shaft hides it (`thin.y` × the drawn fog's depth to the shaft).

The sea in a storm: `ocean/shading.md`, "Gale sea".

## Distant rain

The data's drop count (2000) fills only the 24 m round the eye (`weather.md`, "Rain and
snow"). With `[Video] DistantRain` (`WeatherSettings::distant_rain`, on by default) the rain
pass draws up to 14 000 more streaks (`DISTANT_RAIN_DROPS` × the rain's strength) in a 64 m
box, fading in from 5 to 11 m, four times a drop's width and 75 ms of fall long (the near
drops 30 ms): each stands for the drops round it. They stand in the world as the near drops
do ("Rain in the world"). They fall, slant and are lit as the near drops (`precip.wgsl`, instances past
`storm.counts.w`). No buffers, no CPU work per drop.

## Rain in the world

Drops, flakes and splashes stand in the world, not round the camera: moving or turning the
view moves past them. Their boxes wrap round the eye at world positions: the shader takes the
render origin's world position reduced by 768 m (`RAIN_PERIOD_M`, a whole number of every
box), `StormUniforms::anchor`. The way the wind has carried them is summed step by step
(`storm::RainDrift`), so a change of wind turns the rain and does not make it jump. Drops on the lens
stay on the lens. Tests: `gpu_sea_and_wake_do_not_move_with_the_render_origin` (every
weather), `gpu_rain_and_snow_stay_put_when_the_view_turns`,
`rain_does_not_jump_when_the_wind_changes`.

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
rain, in the lightning season; 0 otherwise.
Full overcast: an overcast or storm deck (the mix towards overcast on a broken one) times
a smoothstep of the cover from 0.7 to 0.85 (`LIGHTNING_COVER`, *our choice*: rain raises the
cover to at least 0.85). Season: the weather's own season share
(`opensh_sim::weather::season_share`, `simulation/sensors-light-weather.md`) on today's date
where the boat is, over 0.5 (`LIGHTNING_SEASON`, *reference*): April to September in the
north, October to March in the south, all year near the equator.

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

## One storm value per frame

Every storm term comes from one weather per frame: `opensh::sky::MissionSky` holds the
weather drawn (followed from the simulation's `WeatherView` with each new snapshot), hands
it to the renderer once a frame (`MissionSky::drawn_weather`, `Renderer::set_weather`) and
reads the lightning's strength from the same value. The renderer builds the frame's weather
block once from it (`WeatherState::prepare`), and every pass reads that block or its
companion: the sky, the sea, the fog and the lights the deck's overcast share
(`clouds.w`), the rain's strength (`precip.y`, the rain's haze `fog.z`, the rain on the sea
`wind.w`); the volumetric clouds the storm deck's share (`CloudVolume::storm`); the rain
pass the drop count (`weather.md`, "Rain and snow"). No pass keeps a value of an earlier
frame or a default while the weather is set (tests `weather::storm_set_tests`,
`sky::storm_set_tests`); indoors the block is off.

## Rain splashes

On near upward-facing surfaces in rain (`precip.wgsl` `vs_splash`, *our choice*: the data
has no rain splash; the look after an agent playing the original with OAE: rain covers the
sea with white crowns well past the boat). Each instance owns a spot in a world square
(`SPLASH_BOX`: 24, 64, 128 or 256 m, wrapping ahead of the eye) and comes back every 0.35 s
at a new place in it. The vertex stage finds the surface under the spot in the scene depth
(four steps from the sea's level, one in three from deck height), keeps it within 140 m on a
surface facing up (normal y ≥ 0.7: the sea, decks, tower tops, the ships near), at least 3 m
from the eye (fading in over the next 2 m) and at most 24 px wide on screen, and draws a
crown with a jet in the middle that widens and fades, lit like the rain (by day at least
1.6 × the haze band). Near ones are 10 cm wide and live 0.12 s; from 8 to 35 m they grow to
42 cm and 0.22 s, each standing for the largest drops of its patch. Instances: 12 000 × the
rain's intensity × `precipitation_density`; strength √intensity. Splashes need no geometry
list, so they fall on any deck in view.

## Lens droplets

Water on the lens in the tonemap pass (`tonemap.wgsl` `through_drops`), for the main view
only, not in a room. The look is *our choice* after an agent playing the original at the
periscope in rain: beads of mixed sizes that sit still, and now and then a heavy drop that
runs down the glass and leaves a trail.
- **Beads**: three layers of cells (13 over the picture's height, each next 1.9 × finer),
  up to 0.62 of the cells wet on a fully wet lens (`BEAD_COVER`). Few large, many small, none
  quite round; each lands at once, sits 8–20 s and dries.
- **Running drops**: at most one to a column (5.5 over the height); it sticks and slips down
  a wavering way at `WaterSpeed` × 0.016 picture heights per second (`RUN_OFF_PER_SPEED`)
  × 8 (`RUN_SPEED`, the heavy drop's), wipes the beads off its way and leaves a thin trail
  for about 5 s.
- **Optics**: a drop is a small lens: the picture inside it is turned over, shifted by the
  data's `DifractionCoef` × 1.6 at the rim, dark along the upper rim and light along the
  lower, softened by the data's `MaxBlurMipMap` texel size. Between the drops the data's map
  (`WaterDroplets.tga`: R, G the shift, A the water) ripples the picture faintly
  (`FILM_BEND`).

Wetness (`opensh::sky::LensWater`): the rain's intensity in the views through a lens in the
open — the periscopes, the bridge (camera and binoculars), the UZO, the guns' sights (*our
choice*; the outside cameras stay dry in rain, no drops on the external views).

**Drops and dip blur from the sea** (`sky::DipTimers`): only a camera whose library chain
carries `CameraEffects` (`data/Library/Cameras.dat`, *data*: `DropsDuration`,
`BlurDuration`, `Radius` in model units of 10 m; `station_eye::CameraEffects`) takes them:
stock the two periscopes (4 s, 3 s, 0.3 m); OAE also the UZO (10 s, 10 s, 1 m), the
binoculars (15 s, 15 s, 1 m), the bridge camera (2 s, 1 s, 1 m), the deck gun (4 s, 4 s,
0.3 m) and the ship camera (1.6 s, 1 s, 0.3 m), its periscopes' blur 1 s; GWX as OAE with its
own durations, the observation periscope 5 s and 4 s, and the external free camera (1.6 s,
0.8 s, 0.3 m). From the lens's height over the sea under it, each frame (the rule
*reference*):
- coming out after being under: the drops at full strength (`DropsDuration` left);
- above, the last height within `Radius`: at least `(1 − height / Radius)` of them;
- going under after being above: the blur at full strength (`BlurDuration` left);
- below, the last depth within `Radius`: at least `(1 + depth / Radius)` of it;
- each strength is the time left over its duration, falling to 0.

The drops' strength is the lens's wetness where it is more than the rain's (an outside camera
with the controller shows them alone while there are any); none are drawn under the sea. The
blur goes through the scene's blur (the periscope's motion blur's input; the larger of the
two): its strength × the main blur effect's full radius, 2^`MaxBlurMipMap` px (*data*,
`Effects.cfg [BlurEffect]`, 16 px in every set). Another camera starts dry and sharp. The
drops and blur run on the wall clock.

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
| `STORM_HAZE_LUMA`, `OVERCAST_HAZE_LUMA`, `STORM_GREY`, `STORM_FULL_RAIN` | 0.11, 0.3, 0.6, 0.9 | our choice |
| `WX_SHAFT_TILE` | 13 km | stock's cloud tile |
| `DISTANT_RAIN_DROPS`, `FAR_RAIN_BOX`, `FAR_RAIN_NEAR`, `FAR_RAIN_WIDTH`, `FAR_STREAK_TIME` | 14 000, 64 m, 5–11 m, 4, 75 ms | our choice |
| Flash height, distance, interval | 200 m, 1.2–1.8 km, 10–20 s | data (`Flash`) |
| Sprites, lives, curves, light colour, intensity, range, flicker | as stored | data |
| `FLASH_SPRITE_RADIANCE`, `FLASH_AMBIENT`, `FLASH_DECK_GAIN` | 20, 0.15, 2 | our choice |
| `FLASH_GLOW_RADIANCE`, `FLASH_GLOW_RIM`, `FLASH_FOG_SHARE`, deck mip | 2.5, 0.35, 0.5, 3 | our choice |
| Storm strength | full overcast share (deck × cover ramp), in the season | our choice |
| `SPLASH_PERIOD`, `SPLASH_LIFE`, `SPLASH_NEAR`, `SPLASH_FAR`, `SPLASH_SIZE`, `SPLASH_MAX_PX`, `MAX_SPLASHES` | 0.35 s, 0.12 s, 3 m, 140 m, 0.1 m, 24 px, 12 000 | our choice (real drops) |
| `SPLASH_FAR_SIZE`, `SPLASH_FAR_LIFE`, `SPLASH_GROW`, `SPLASH_OVER_HAZE` | 0.42 m, 0.22 s, 8–35 m, 1.6 | our choice |
| `SPLASH_BOX`, `RAIN_PERIOD_M` | 24, 64, 128, 256 m; 768 m | our choice |
| `RAIN_NIGHT_SATURATION`, `RAIN_NIGHT_SEA`, `RAIN_NIGHT_SUN_DEG`, `NIGHT_RAIN_GREY` | 0.35, 0.45, 2° → −6°, 0.6 | our choice |
| `DifractionCoef`, `WaterSpeed`, `MaxBlurMipMap`, drop map | 0.03, 3, 4, `WaterDroplets.tga` | data (`Effects.cfg`) |
| `BEAD_LAYERS`, `BEAD_CELLS`, `BEAD_FINER`, `BEAD_LIFE`, `BEAD_COVER` | 3, 13, 1.9, 14 s, 0.62 | our choice |
| `RUN_COLUMNS`, `RUN_SPEED`, `RUN_TRAIL`, `RUN_PAUSE`, `RUN_OFF_PER_SPEED` | 5.5, 8, 5 s, 9 s, 0.016 | our choice |
| `DROP_BEND`, `FILM_BEND`, `DROPLET_TILES` | 1.6, 0.08, 10 | our choice |
| `CameraEffects` `DropsDuration`, `BlurDuration`, `Radius` | per camera (above) | data (`Cameras.dat`) |
| Drop and dip-blur rule | full on crossing, `1 ∓ depth / Radius` near the surface | reference |
| `LENS_SPRAY_FULL`, `LENS_SPRAY_DRY_S` | 2, 4 s | our choice |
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
the attack periscope and the UZO. The intended look by day on the external camera: slanted
streaks and grey haze, no drops on the external camera; lightning strikes only under a full
overcast in the lightning season.

## Cost

`stress_weather_cost` (`cargo test -p opensh-render --release --test it stress_weather_cost
-- --ignored --nocapture`; 1920×1080 over the sea, frame + readback, best of three): the
storm with its splashes 2.33 ms against 2.37–2.41 ms without them (within the noise); with
a lightning flash (bolt and both glows) and drops on the lens 2.42–2.45 ms, about 0.1 ms
more. `frame_bench` `sea-storm` and `rain` (stock, two runs each way) show no change (GPU
2.43–2.84 / 2.55–2.58 ms), but their forced weather is still building up in the measured
20 s, so they hardly load these draws.

`frame.json` GPU times (2560×1440, RTX 4090 shared with other work, each three runs, set
against the bloom pass, which none of this changes, because the clock varied): distant rain
within the noise; the drops on a wet lens about 0.07 ms, only in the views through a lens.
`[Video] DistantRain` off and a lower precipitation density take the rain's share away.
