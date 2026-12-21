# Audio: tests

## Tests

- Unit (default): mixer maths (pass-through, centre level, gain sums, mono down-mix),
  looping, resampling and pitch, the pitch ramp (`set_pitch`), delay, stealing the quietest voice (a bed never taken), buses and ramps, the table's channel levels, pan, attenuation curve,
  low-pass, Doppler (the factor scales the speed), the roll-off (air and water, no taper), the cut beyond `MaxRadius` (a one-shot never heard, a loop heard again in range), per-play radii, the `PitchVar` draw,
  the decibel law (`volume_levels_are_heard_in_decibels`, `every_play_is_heard_at_the_tables_level`),
  determinism; WAV round trip/chunks/8-bit; bank resolution, variants,
  cache eviction; speech index; message-table parsing; speech queue order, interrupts,
  per-speaker exclusion, per-speaker lists and their bound, duplicate merging, timeouts in
  game minutes at 1024× and a clock set back, whole utterances in order; intercom filter band (Goertzel, 60 Hz and
  12 kHz at least 20 dB under 1 kHz); `sdl` round trip, tree and error cases; the one-shot
  gate (`limit`: radius, per-source merging, per-sound window, global cap and replacement, a
  30 s flood of ten mounts).
- Streaming and music (`tests/it/streaming.rs`, default, offline backend with synthetic WAV files in
  memory, streams pumped before each render): a stream plays once and ends,
  the same mix twice from the same start, a 120 s
  looping render (resampled 22.05 -> 48 kHz) with zero underruns and no step at the loop point,
  playlist in sequence and as a seeded random pick, debounce / minimum duration / victory
  override / `LOOP`, the gapless hand-over at a track's end, placeholder and missing tracks;
  unit tests for the pump, the creak model, `MusicConfig` and the music player (`music.rs`:
  the falling level, the load window, Begin first, headphones forgotten without a rise).
- Real data (`#[ignore]`): `real_sdl_*` (formats), `real_audio_*` (resolved files per set,
  WAV + Vorbis + voice-line decode, decode of every table sound, `decode_every_sound_file`
  (every .ogg/.wav of each set, whole-file and streaming open), offline render
  determinism, `music_config` on all three sets, `stream_music_matches_full_decode`,
  `mp3_gramophone`, `music_player_offline`, `hull_creak_files`); in the game crate
  `real_gun_audio_escort_engagement` (gun reports and voices, see "One-shot limits" in [one-shot-limits.md](one-shot-limits.md)); in
  opensh-gamesound `real_sound_engine_pitch_follows_the_telegraph` (the stock VIIC per
  telegraph order, surfaced on the bridge and at 30 m inside: the own engine loop's and the
  screws' rate in the mixer equals `engine_pitch` of the order's rpm); the sound map's
  unit tests (`opensh-gamesound` `sound_map::tests` for the engine curves, hydrophone, the sinking sound's start, range and hull level, a model's radius,
  pings and fittings; `ambience` for the bed switch, the wind's gusts and the bed levels), and
  real-data beds (`real_sound_beds_switch_in_five_steps_and_follow_the_place`,
  `real_sound_radio_room_bed_replaces_the_interior`, `real_sound_room_clock_follows_the_distance`,
  `real_sound_wind_gusts_with_silences_louder_with_the_wind`,
  `real_sound_hydrophone_bed_replaces_the_room_quickly`, `real_sound_mission_start_fades_in`,
  `real_sound_camera_library_places`, `real_sound_sinking_hull_fades_in_the_headphones`,
  `real_sound_a_slow_sinking_is_heard_to_the_end`). Stress: `stress_audio_mixer_voices`.
- The example browses and plays:
  `cargo run --release -p opensh-audio --example play -- --data ../assets/stock --list [prefix]`,
  `--sound <name> [--at X,Y,Z] [--seconds S] [--render out.wav]`, `--file <path>`,
  `--speech`, `--decode-all`.
