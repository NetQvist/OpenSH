# 0018 — Audio: output, decoding and our own real-time mixer

**Status:** Accepted (2026-12-12). Builds on 0006 (crate `opensh-audio`, layer 3), 0010
(audio thread never blocked) and 0002 (GPL-3-compatible licences).

**Context:** OpenSH plays the original game's own sound files the way its sound table
(`notes/formats/sdl.md`) describes them. The data holds 16-bit (a few 8-bit) PCM WAV files
and Ogg Vorbis files (voice lines, music; `notes/formats/media.md`), plus one MP3 that no
table record names directly. The game needs many simultaneous positional loops (engines,
propellers, wakes of every ship in range), one-shots (explosions, pings), voice lines and
music, with volumes per category (the options screen has General, Music, FX and Speech
dials), a muffled sound when the listener is inside the hull or under water, and headless
runs and tests without a sound card.

**Decision:**

| Need | Choice | Licence | Why |
|------|--------|---------|-----|
| Output device | `cpal` 0.18 (feature `device`, on by default) | Apache-2.0 | Pure Rust API over WASAPI (Windows) and ALSA/PulseAudio/PipeWire (Linux); the de-facto standard; callback on the driver's real-time thread; fixed period sizes where the device allows. |
| Vorbis decoding | `lewton` 0.10 (with its `ogg` dependency, default features off) | MIT / Apache-2.0 (`ogg`: BSD-3-Clause) | Pure Rust, small, Vorbis only — the only compressed codec the sounds use. |
| WAV decoding | our own reader (`opensh_audio::pcm`) | — | RIFF/WAVE PCM is a few dozen lines; handles the chunks the data has (`LIST`, `id3 `, `bext`, `junk`, `fact`), 8/16/24/32-bit and float. |
| Game → audio thread commands | `rtrb` 0.4 (single-producer single-consumer ring) | MIT / Apache-2.0 | Wait-free, no allocation on push/pop; one ring for commands, one for events back. |
| Mixer, resampling, 3D, filters | our own (`opensh_audio::mixer`, `spatial`) | — | Small, deterministic, exactly the features the table needs; no engine-wide audio framework (`kira`, `rodio`) whose voice model and threads we would have to work around. |

1. **One mixer on the audio thread.** The `Mixer` lives inside the device callback. It
   never locks, allocates, frees, decodes or does I/O: voices live in a pre-sized array,
   sample buffers arrive as `Arc<PcmBuffer>` in a `Play` command and leave again in a
   `Finished` event so the last reference drops on the game thread.
2. **Decoding off the audio thread.** `SoundBank` decodes lazily into an LRU cache with a
   byte budget (default 256 MiB, 16-bit samples). The game thread decodes on first use;
   long files (music) should be preloaded by a pool job (`SoundBank::preload`). Streaming
   decode for music is deferred until measurements ask for it.
3. **Three backends, one mixer.** *Device* (cpal), *null* (no output; `Audio::update(dt)`
   advances the mixer so voices end and events arrive as with a device; used headless and
   when no device opens) and *offline* (the caller renders the mixer into a buffer; tests
   and rendering to a file). Tests never play sound.
4. **Deterministic mixing.** No randomness or clock in the mixer: the same commands at the
   same render positions give bit-identical output. Random volume/pitch variation from
   the table is drawn on the game side from a seedable generator.
5. **Mixer model.** Stereo internally (down-mixed for mono devices, first two channels on
   multi-channel devices); linear-interpolation resampling with pitch; 256-frame blocks
   with per-block gain/pan/pitch targets interpolated linearly inside the block (no
   zipper noise); equal-power panning; inverse-distance attenuation from the table's
   radii (a modelling choice — the radii's exact meaning is only Likely); Doppler scaled by
   the table's factor; a one-pole low-pass for "exterior sounds heard from inside the hull
   / under water" and per-voice occlusion; four buses (effects, speech, music, ambience)
   and a master, all with ramps; voice stealing by table priority, then loudness.
6. **Event mapping stays in the game.** `opensh-audio` knows sound names, not game
   events; the game maps its simulation events to table names (`documentation/audio.md`).

**Consequences:**
- Linux builds of the `device` feature need the ALSA development package
  (`libasound2-dev` or equivalent); `--no-default-features` builds without any system
  audio library (null and offline backends only).
- The one MP3 (the gramophone folder) is not decoded; adding MP3 later means `symphonia`
  (MPL-2.0, GPL-compatible) behind a feature, or a dedicated decoder.
- Latency is the device period plus the OS mixer: we request 512 frames (≈ 5-11 ms) and
  fall back to the device default; commands take effect at the next callback.
- Upgrading `cpal` touches only `opensh-audio/src/device.rs`.
