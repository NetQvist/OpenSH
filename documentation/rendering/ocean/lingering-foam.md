# Rendering: lingering foam

Part of `rendering/ocean/README.md`. **An enhancement beyond the original** (ADR 0009,
"improve on the original"): the original's foam comes and goes with its sources (the
whitecaps with their crests at the data's `SeaFoam` rates, the wakes along their trails,
splashes with their particles). OpenSH leaves a thin foam on the water after a breaking
crest, a hull's bow wave and wash, a wake, a splash or a sinking has passed, fading and
drifting with the water. It is ours on purpose: do not remove it to match the original.
It only changes the look: nothing reaches the simulation, and it never shows what the
player could not see (see "What it never shows").

Code: `opensh_render::pass::ocean::linger` (sources, drift, constants),
`pass::ocean::foam_history` (the map and its step), `shaders/ocean.wgsl`
(`foam_history_step`, `lingering_sources`, `lingering_foam`, the `fs_main` block after the
sea patches).

## Setting

`GraphicsSettings::lingering_foam` (on by default), the Graphics page's row "Lingering
foam", saved as `[Video] LingeringFoam=0/1` (`game/settings.md`). Off: the map's lingering
channels are neither kept nor drawn; the frame is the one without the feature (the
whitecaps' own foam history still runs where the data's rates ask for it).

## How it works

- **The map**: the whitecaps' foam history round the camera (`shading.md`, "Foam rise and
  fade": 512 × 512 texels of 2 m, world-anchored, recentred in whole texels, one compute
  step a frame on the effects clock) carries two more channels: **z** what whitecaps leave,
  **w** what hull wakes, splashes and sinkings leave. With the setting on the map is kept
  whether or not the data's whitecap foam has rates.
- **Feeding** (each step, per texel): z takes at least `WHITECAP_CAPTURE` (0.4) of the
  visible cover of the whitecap level the history holds there (`whitecap_cover_of`: the
  whitecaps' soft edge, `smoothstep(0.25, 0.95, level)`); w takes at least
  `EVENT_CAPTURE` (0.5) of the foam of the sea's own terms there, read at the texel's size
  with a neutral pattern: the surface hulls' wakes (`sample_wakes` with `hull_only`: the
  band along the hull, its wash, the trail), the hull maps' white water (the bow crest and
  wash of the nearest hulls, every map in use, `hulls-in-water.md`, "More than one map")
  and the sinking ships' patches
  (waterline foam, boils; oil adds none), and of the splashes.
- **Splashes** (`linger::foam_sources`, at most 32 a frame, the strongest kept, each a
  ragged disc fixed to its splash): a water column spreads with its base surge to
  21 m × strength^(1/3) (the surge's mean speed over its time scale,
  `effects::particles::bursts::base_surge`), a shell's splash to 0.4 of that (the
  particles' 18 m against 45 m), a dome to 15 m × strength^(1/3) (its spray's radius),
  their strength falling over 6 s. **From the data**: an effect of the data (the depth
  charges' water explosion, shell splashes, damage zones' effects) feeds foam by its flat,
  blended, white sprites (`Alignement` 2, `DataBitmap::flat`, colour luminance at least
  0.5: the data's dark flat sprites are oil), while they live (`start` to the emitter's
  life + the sprite's life), reaching the emitter's offset + radius + half the sprite's
  largest size, at the sprite's opacity; an effect seen under water only feeds none.
- **Fading**: z falls to 1/e in `WHITECAP_KEEP_S` (4 s), w in `EVENT_KEEP_S` (40 s).
- **Drift**: the lingering channels move with the water's wind drift, `WIND_DRIFT` (3 %)
  of the effects' wind: an offset within a texel kept on the CPU (`linger::Drift`), whole
  texels shifted by the step, so the foam moves without being blurred by resampling. The
  orbital motion of the waves needs nothing: the map is read at the surface's reference
  point, so the foam rides the waves as the wakes' foam does.
- **Drawn** as the wakes' lace (`wake_lace`, the data's wake foam frames, hue and light):
  `wake.foam = max(wake.foam, lingering)`, where it is more than the foam there now. The
  whitecaps' share counts only as far as it exceeds `WHITECAP_CAPTURE` × the cover of the
  level the history holds now, so a crest's own foam is not doubled and its lingering foam
  grows in as the whitecap fades at the data's rate. Faded towards the map's edge and with
  the camera's distance as the wakes' foam (`WAKE_FADE_RANGE`, `WAKE_FADE_DEPTH`), thinned
  by oil like the wakes'. Seen from below too (the wake foam's underside term).
- **A fresh map** (first step, a jump of the effects clock over 2 s, the camera moved past
  the map, the setting turned on) starts the lingering channels empty and feeds them from
  the next step on, so a single frame after a fresh start shows nothing of it.
- **Order in the frame**: the step runs after the frame's wakes, sinking patches and hull
  map are written (`Renderer::prepare_effects`), before the forward pass.

## The calm band

The same setting draws the calm band a surface hull leaves behind its white water
(`wake::CalmBand`, `effects/wake/physics.rs`; `rendering/effects/wake-physics.md`,
section 3, "The calm 'dark' wake", and "What this means for OpenSH", 3). In real seas it is
the longest-lived and most widely seen part of a wake: the turbulence and then the
surface films the wake sweeps together damp the short waves in a smooth band two to
three beams wide that outlives the foam by minutes to an hour, fading sooner the stronger
the wind, not seen at all in rough seas. The original draws nothing past its strips; this
is ours on purpose, like the lingering foam: do not remove it to match the original.

- **The trail is kept longer**: with the setting on a surface hull's trail is packed for
  the band's life (`CalmBand::kept`, up to the presentation's ten-minute track), the part
  past the foam's life resampled apart and coarser (`curve_trail_into`, 6–20 points), so
  the foam keeps its own points; where the wakes' shared points would leave the farther
  wakes too few for their foam, the band yields (`FOAM_ROOM`). Chunks of trail with no
  foam carry their half width negated: the lingering foam's sources skip them.
- **How strong**: per trail point `share · smoothstep(0.5, 3 m/s, U) · e^(−a/decay) · (1 −
  smoothstep(0.7 life, life, a))` (`CalmBand::at`, `WakeUniforms::calm`): `decay` 300 s up
  to 3 m/s of wind, shorter in proportion above it (`CALM_DECAY`, `CALM_LIGHT_WIND`), the
  life three decays and at most 600 s (`CALM_LIFE_MAX`), `share` falling from 1 to 0
  between 10 and 13 m/s (`CALM_ROUGH_WIND`, `CALM_GONE_WIND`: a rough sea); the wind the
  effects frame's. Surface hulls only (a submerged hull's or a torpedo's track would
  tell the player more than the data's trail).
- **Drawn** across the trail's width as its strip (`sample_wakes`, `WakeSample::calm`), it
  damps the short ripples and the micro roughness as the calm water beside the hull does
  (`wake-foam-trail.md`, "Calm water beside the hull"): from above a smoother band that
  mirrors the sky more evenly and cuts the sun glitter. Seen from above the water only
  (from below the smoother surface showed through the water's fog).
- **Off**: no trail is kept past the foam and nothing is damped there; the frame is the one
  without the band (`gpu_the_calm_band_smooths_the_sea_past_the_foam`).

## What it never shows

- No torpedo tracks (bubbles or a steam torpedo's strip) and no submerged hull's wake feed
  it: their tracks would stay visible longer than the data's trail and tell the player
  more. Only surface hulls, which are in view themselves.
- The captures are below 1: lingering foam is always fainter than the foam that laid it,
  and it only reaches 512 m round the camera.

## Values

All *ours* (no set's data has a foam memory, a surface drift or a current): the constants
above, listed in `open-values/rendering-world.md` ("Lingering foam"), and the calm band's,
in `open-values/guesses-audit.md` ("Wake model from physics"). The data still gives
the whitecaps' own rise and fade, the wake foam's frames, hue and layers, and the data
effects' sprites and sizes.

## Cost

More work in the foam history's 512² compute step, which already ran a frame for the
data's whitecap rates: the hull wakes, the hull map, the sinking patches and the splashes
read per texel (wakes outside their bounding circles skipped at once, no Kelvin waves), and
two more texture reads per sea pixel where the setting is on.

Measured on the stock convoy by day from the bridge (`tools/frame_bench.py --scenes
convoy-day`, 1920×1080, high settings, RTX 4090, `[Video] LingeringFoam` 1 and 0
alternately, two runs each of 600 frames, on a machine shared with other jobs): GPU total
4.77 and 4.57 ms on against 4.67 and 5.06 ms off, the forward pass 3.57 and 3.34 against
3.52 and 3.74 ms; no difference beyond the runs' spread (about ±0.3 ms). The GPU timer's
total starts at the first timed pass, so the compute step itself (recorded before it) is
not in that figure; its share was not resolved separately.

The calm band's cost is in "Cost" of `rendering/effects/wake-wash-and-cost.md`.

## Tests

`linger::tests` (the drift's whole texels and offset; splash and data-effect sources),
`gpu_lingering_foam_stays_after_a_splash` (a water column's foam is still there half a minute
after the effect ended, drifted, and only with the setting on),
`the_calm_band_outlives_the_foam_and_fades_with_the_wind` and
`gpu_the_calm_band_smooths_the_sea_past_the_foam` (the calm band). Stills:
`cargo run --release -p opensh-render --example linger_shot -- <folder> [--off]` (a hull
under way at 10 m/s wind, two water columns, a minute of frames).
