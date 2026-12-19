# Audio: mixing rules

## Mixing rules

- **Volume is a decibel law.** A sound's volume is a level on the table's 0..100 scale, heard
  as `bank::level_gain(level)`: level 100 is gain 1 and every point below it 0.94 dB lower
  (level v → 0.94·v − 100 dB relative to full, so 90 is −9.4 dB, 50 is −47 dB, 0 is silence;
  `LEVEL_SPAN_DB`). The game's volume factors (a place's share, an engine's level, a cue's
  `volume`) multiply the record's level *before* it is converted, never the gain after it:
  `bank::factor_gain(level, factor)` is `level_gain(level × factor) / level_gain(level)`, the
  gain a `PlayParams::volume` carries on top of the record's own (`SoundDef::level` is the
  record's `Volume / 100`, `SoundDef::gain` its `level_gain`). `VolumeVar` is read but never
  applied: every play of a sound is heard at the record's level (`every_play_is_heard_at_the_tables_level`);
  only the pitch varies, by `PitchVar`.
- **Gain** = the level's gain (above) × bus × master × distance × occlusion (−6 dB at full)
  × environment gain (exterior voices).
- **Distance** (3D voices with a position): 1 inside `MinRadius`, `min / (min + rolloff ×
  (d − min))` beyond, silent from `MaxRadius` on with a short linear taper over the last 5 %
  of the range (`EDGE_TAPER`) so the cut does not click. The roll-off factor is the
  environment's: `ROLLOFF_AIR` 1.0 (the plain inverse-distance law, `min/d`) for every listener
  place but `ROLLOFF_WATER` 0.7 with the listener under water (sounds carry farther there;
  `sound_map::environment`). The radii's meaning is Likely.
- **Pan**: equal-power from the side component of the direction in listener space; sources
  inside `MinRadius` move towards the centre. Non-3D mono plays centred at 1/√2 per
  channel, stereo files pass through.
- **Pitch**: table pitch (± `PitchVar`) × play pitch × Doppler (the table's `DopplerFactor`
  scales the *velocities*, listener's and source's, and the physical shift `(c + v_l) /
  (c − v_s)` is taken of those: factor 0.5 sounds as if everything moved at half the speed;
  an aircraft's 0.9 at 100 m/s straight at the listener gives 343 / (343 − 90); clamped 0.5..2;
  speed of sound from the environment: air 343 m/s, water 1500 m/s);
  linear-interpolation resampling from the file's rate. `set_pitch` replaces the play
  pitch (callers pass table pitch × factor) and ramps to it per block;
  `Mixer::voice_pitch` reads a voice's rate factor now (pitch × Doppler), and
  `GameAudio::loop_pitches` lists a unit's sounding loops with it (offline output; tests).
- **Low-pass**: one-pole; exterior voices get the environment cut-off (inside the hull,
  under water), every voice its occlusion cut-off (20 kHz → 400 Hz).
- **Loops, delay, fades**: `Loop` loops seamlessly; `Delay` holds the start; stops fade
  (at least one 256-frame block, click-free); gains, pitch, buses and master ramp linearly.
- **Voice limit** (`MixerSettings::max_voices`, default 96): a new voice replaces the
  least important (table `Priority`, larger = more important — semantics Unknown), then
  quietest, voice; a less important new voice is dropped.

## Buses

| Bus | Records |
|-----|---------|
| Music | `Category` 0, `Music.*`, `Menu.Music.*` |
| Ambience | `Category` 2 (`Ambient.OceanSkyline`, `…Light`, `Hydrophone`, `Interior`, `Underwater`), other `Ambient.*` (wind, rain, harbour) |
| Speech | `Category` 3 (`Speech.Voice`, a placeholder) and all voice lines (`play_file`) |
| Effects | everything else (`Category` 4, the generic one; 5 = fires and flares, 6 = water splashes in OAE) |

The options screen's General / Music / FX / Speech dials map to master / Music / Effects
(+ Ambience) / Speech.
