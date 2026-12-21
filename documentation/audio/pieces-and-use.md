# Audio: pieces and use

## Pieces

| Module | What |
|--------|------|
| `opensh_formats::sdl` | `SoundTable::parse`: the full record tree (name, file, folder, loop, play, volume ± var, pitch ± var, 3D, Doppler, min/max radius, category, priority, delay; unknown keys kept), `find`/`get` by name, `parent`/`children`/`roots`, `sounds_under(prefix)`. |
| `bank` | `SoundBank::open(files)` finds the one `.sdl` under `data/Sound` by extension, resolves every `WaveName` (as a path below `data/Sound`, else by file name in any sub-folder), converts records to `SoundDef` (volume level and its decibel-law gain `level_gain`, bus, radii …), decodes lazily into an LRU cache with a byte budget (`with_budget`, default 256 MiB), `preload` for worker threads, `variants(path)` for numbered file series. `SoundFiles` abstracts the file source (`Vfs`, or `MemoryFiles` in tests). |
| `pcm` | `PcmBuffer` (interleaved `i16`, mono/stereo), `decode` by magic: own RIFF/WAVE reader, Ogg Vorbis via `lewton` (a stream it refuses, e.g. one GWX speech file, falls back to `symphonia` Vorbis through `mp3::Mp3Reader::vorbis`; see [vorbis-fallback.md](vorbis-fallback.md)), MP3 via `mp3`; `encode_wav` for tools. |
| `mp3` | `Mp3Reader`: pull decoder over `symphonia` (MP3 only, MPL-2.0). |
| `stream` | Streaming decode: `PcmSource` (Vorbis, MP3, WAV), `Pump` fills a wait-free ring of stereo `i16` from a decoder thread (`spawn`; device and null backends) or on the caller's thread (`fill`: the offline backend keeps its pumps and `Audio::pump_streams` fills them before each render, so an offline mix with music or other streams is the same every run; `step` by hand); looping restarts the decoder and keeps pushing (no gap); `StreamShared` counters (pushed/consumed frames, underruns, ended). |
| `music` | `MusicPlayer`: a playlist per situation from `music.cfg` (`opensh_formats::music`), debounce, random pick (repeats allowed) or sequence, streamed tracks; the hand-over: Begin first, a 3 s load window, the old track falling 100 − 40c² over `FadeTime` then cut, the new at full level (`fade_out_level`, `LOAD_WINDOW`); `rise_level` on leaving the headphones. |
| `creaks` | `HullCreaks` (seeded schedule: reference-point depth -> level 1..4 by fixed steps, a growing interval, the playlist pick; `creak_level`, `interval_range`, `pick_level`) and `CreakSounds` (the four files and the playlist record's volume). |
| `spatial` | `Listener`, `distance_gain` (with the roll-off factor, `ROLLOFF_AIR` / `ROLLOFF_WATER`), `pan`/`pan_gains`, `doppler`, `cutoff`/`lowpass_coefficient`, `occlusion_gain` — pure functions. |
| `mixer` | `Mixer` (audio thread) + `MixerLink` (game side): `Command`s in, `Event::Finished` out through `rtrb` rings. |
| `audio` | `Audio`: the game-thread API and the backends. |
| `speech` | `SpeechIndex`: crew voice lines by voice set, role, mood and line text; `MessageTable`: the crew messages of `Cfg/Message_*.cfg` (priority, timeout, slot alternatives; `find(file, phrase)`). |
| `speaker` | `SpeechQueue` (pure priority queue of utterances), `SpeechPlayer` (plays it on an `Audio`), `intercom_filter`; see [crew-speech.md](crew-speech.md). |
| `limit` | `OneShotLimiter`: the one-shot gate (distance, per source, per sound, global cap keeping the loudest); see "One-shot limits" in [one-shot-limits.md](one-shot-limits.md). |

## Using it

```rust
let files: Arc<dyn SoundFiles> = vfs.clone();            // Arc<Vfs>
let bank = Arc::new(SoundBank::open(files)?);
let (mut audio, _device) = Audio::open_device_or_null(bank, MixerSettings::default(), Some(512));
let engine = audio.play("Ship.Destroyer.Engine", PlayParams::at(pos))?;   // loops (table)
audio.set_listener(Listener { position, forward, up, velocity });
audio.set_position(engine, pos, vel);
audio.set_pitch(engine, 1.2, 0.5);                       // ramp over 0.5 s
audio.set_environment(Environment { exterior_cutoff_hz: 900.0, exterior_gain: 0.6, ..Default::default() });
audio.set_bus_volume(Bus::Music, 0.5, 1.0);
audio.stop(engine, 0.3);                                 // fade out
audio.update(dt);                                        // once per frame; audio.finished()

// Music: playlists per situation (`Music/music.cfg`), streamed, handed over.
let cfg = MusicConfig::parse(&bank.read_file(&bank.resolve("Music/music.cfg").unwrap()).unwrap())?;
let mut music = MusicPlayer::new(cfg, seed);             // shuffle; .with_order(Order::Sequence)
music.set_situation(Situation::Battle);                  // takes effect after the config's timing rules
music.update(&mut audio, dt);                            // every frame, after audio.update(dt)
music.play_file(&mut audio, &bank.resolve("Menu_Master LOOP.ogg").unwrap(), true)?; // menu/credits

// Any long file: decoded ahead on its own thread, never on the audio thread.
let id = audio.play_stream(&path, StreamParams { looping: true, ..Default::default() })?;
audio.stream_info(id);                                   // queued seconds, underruns, ended

// Hull creaks: the game feeds the reference point's depth every frame, wherever the player listens.
let mut creaks = HullCreaks::new(seed);
let sounds = CreakSounds::from_bank(&bank);
if let Some(c) = creaks.update(dt, reference_depth) { if inside { sounds.play(&mut audio, &c); } }
```

- `PlayParams` defaults to the table's values; it can override loop, bus, delay, add a
  fade-in, occlusion, "exterior", force 3D, or pick a random numbered variant.
- `play_file(path, bus, params)` plays any file (voice lines) with neutral values.
- Positions are `f32` metres in the engine frame around the local origin;
  the listener and sources must use the same frame.
- Streams (`play_stream`) are 2D stereo on a bus (music by default) with gain and fades through `set_volume`/`stop`; up to 8 at once; the ring holds 4 s by default, so the player sees a piece end 4 s ahead: the next track is chosen `LOAD_WINDOW` (3 s) before the current one ends and starts at its end.
- Backends: `Audio::open_device` (cpal), `Audio::null` (headless: `update(dt)` advances
  the mixer), `Audio::offline` (returns the `Mixer`; call `Audio::pump_streams` and then
  `render(&mut buf, channels)`; `GameAudio::render_until` does both).
- One observer thread for `Audio` (single-producer ring). `SoundBank` is `Send + Sync`.
