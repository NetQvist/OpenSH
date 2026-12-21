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
- **Channels** (*reference*): the table's `Category` is the channel a record plays on
  (`bank::Category`): 0 music, 1 menu, 2 ambience, 3 speech, 4 main effects (the default),
  5 secondary effects, 6-9 four further effects channels (a number past 9: main effects,
  *ours*). Each channel's volume level × the master level multiplies the voice's level
  before the decibel conversion (`Command::SetCategoryLevel`, `SetMasterLevel`;
  `Audio::set_category_level`, `set_master_level`; `bank::level_factor_gain`: the gain
  stands for the level `bank::gain_level`, so a record at 90 on a channel at 0.5 is heard
  at 45). All channels are at 1 unless set, and the game sets none yet: the option dials act
  as linear bus gains (below), not through the channels. Voices without a record (voice lines, streams)
  take the channel of their bus (`Category::of_bus`).
- **Gain** = the level's gain (above) × channel and master levels (above) × bus × master
  × distance × occlusion (−6 dB at full) × environment gain (exterior voices).
- **Distance** (3D voices with a position; *reference*: `MinRadius` and `MaxRadius` are the
  minimum and maximum distances in metres): 1 inside `MinRadius`, `min / (min + rolloff ×
  (d − min))` beyond it up to and at `MaxRadius`, with no taper. Beyond `MaxRadius` a
  source is stopped outright (`spatial::beyond_range`): a loop is silent there, its place
  held, and is heard again from silence when it comes back in range (`Mixer`'s render;
  test `a_loop_is_heard_again_when_it_comes_back_in_range`); a one-shot is ended, so one
  that starts out of range is never heard and one carried out of range does not come back
  (`a_one_shot_beyond_its_range_is_never_heard`; the one-shot gate also drops it before it
  starts). The gain ramps over one 256-frame block, so the cut does not click. A play may
  set its own radii (`PlayParams::radii`: the sinking ship's sound). The roll-off factor is
  the environment's: `ROLLOFF_AIR` 1.0 (the plain inverse-distance law, `min/d`) for every
  listener place but `ROLLOFF_WATER` 0.7 with the listener under water (sounds carry
  farther there; `sound_map::environment`).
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
- **Voice limit** (`MixerSettings::max_voices`, default 96): when full, the quietest voice
  (the gain it was heard at in the last block, its fade included; a source beyond its range
  is silent and goes first) gives way to a new voice at least as loud as it starts; a
  quieter or silent new voice is dropped (*ours*; test `the_quietest_voice_is_stolen`). A bed (a
  loop on the Ambience bus with no place in the scene: the sea, interior, hydrophone and
  radio-room beds, the wind, the rain) is never taken and always gets a place, taking the
  quietest other voice's: it starts silent and is raised by its switch steps, so its first
  level says nothing of its loudness (*ours*; test `a_bed_started_silent_gets_a_place_and_keeps_it`).
  The game starts again any voice it keeps that has ended without being stopped (a unit
  loop once in range, a bed, the wind, a sinking ship's sound, a headphone contact, a
  lifeboat, the interface's held loops; `GameAudio`'s `is_playing`
  checks, test `a_loop_or_bed_the_voice_limit_took_starts_again`). The table's
  `Priority` plays no part: it is no importance. Its one meaning (*reference*: a still
  source without Doppler refreshed only every 2^`Priority` frames) is a saving of work
  OpenSH does not need, refreshing every source every frame (`SoundDef::priority`, read and
  not used).
- **Record defaults** (*reference*): a field the table leaves out reads as `Volume` 100,
  `Pitch` 1, `MinRadius` 10, `MaxRadius` 100, `Category` 4, `Priority` 1
  (`SoundRecord::default`; tests `categories_are_the_tables_channels`,
  `a_record_with_only_its_names_takes_the_defaults`). `PitchVar` is drawn uniformly in [−`PitchVar`,
  +`PitchVar`) per play (`the_pitch_varies_uniformly_by_the_tables_variation`).

## Buses

The buses are OpenSH's mix groups (linear gains: the option dials, the time compression's
shares, the ducking and the start fade), apart from the table's channels above:

| Bus | Records |
|-----|---------|
| Music | `Category` 0, `Music.*`, `Menu.Music.*` |
| Ambience | `Category` 2 (`Ambient.OceanSkyline`, `…Light`, `Hydrophone`, `Interior`, `Underwater`), other `Ambient.*` (wind, rain, harbour) |
| Speech | `Category` 3 (`Speech.Voice`, a placeholder) and all voice lines (`play_file`) |
| Effects | everything else: the menu channel (1) and every effects channel (4, the generic one; 5 = fires and flares; 6 = water splashes in OAE) |

The options screen's General / Music / FX / Speech dials map to master / Music / Effects
(+ Ambience) / Speech.

## Concussion

A blast close to the player's boat rings in the ears (`opensh-gamesound/src/concussion.rs`,
`GameAudio::concussion_events`):

- **Trigger**: an `Explosion` event within `RANGE_SHARE` (2, *guess*) times its lethal reach
  of the boat's reference point. The lethal reach is where the blast's effective charge
  (full within 5 m, falling with the square of the distance) drops to the damage floor of
  20: a stock depth charge (1000) about 35 m, a stock torpedo (2000) 50 m. The camera's
  jolt and the screen fade use the same rule (`game/rendering.md`, "Cameras").
- **Envelope** `k` (*reference*): 5.5 s long, rising from 0 to 1 over the first 0.5 s,
  1 while more than 2 s are left, then falling to 0. A new blast while it holds or falls
  sets the time left back to 5 s; during the rise it changes nothing. It runs on
  simulation time and stops with a pause or when the mission is left.
- **Ring**: the data's `Effects.Blur` record (*data*: looping, level 91, in stock, OAE and
  GWX) starts with the envelope on the effects bus, at the level factor `0.8 + 0.2 k`, and
  stops when it ends.
- **Ducking** (*reference*): every bus (music, ambience, speech, effects) at the level factor
  `1 − 0.13 k`, taken before the decibel conversion as for a sound at full level
  (`concussion::duck_gain`: −12.2 dB at `k` = 1; the per-record level is left out, *ours*).
  The ring's own voice carries the inverse of the effects bus's ducking, so it alone is
  not held down. Buses and ring follow the envelope with a 0.05 s ramp (*ours*).
- Headless runs (`GameAudio::tick`) and the window's event drain raise it with each batch
  of events (`GameAudio::concussion_events`).

## Mission start

A mission's sound fades in (`GameAudio::begin_mission`, `start_fade_factor`, *reference*):
the first update after the start begins a 2 s timer on the shown game time, and the
effects, ambience and speech buses take the level factor `clamp(100 − 20 × time left, 60,
100) / 100`, as for a sound at full level (`bank::level_gain`: level 60 is about −37.6 dB),
rising to full over the 2 s and then 1. The music keeps its own hand-over from the menu
track (*ours*: no dip under the menu track still playing). Buses follow it with a 0.05 s
ramp (*ours*); leaving the mission ends it.

## Bed switch

The ambience beds change in five steps of the level table {100, 99, 97, 93, 86, 30}
(`ambience::Switch`, *reference*; `game/sound.md`, "Ambience"): each step a level factor on
the bed's own level, taken before the decibel conversion, one step per 1/60 s of the sound
clock (about 80 ms in all, the same at any frame rate); each step's gain is ramped over the
step.
