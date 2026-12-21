# Audio

How OpenSH plays sound: crate `opensh-audio` (layer 3) and the sound-table parser
`opensh_formats::sdl`. The data
formats: the sound definition table (SDL) and the media files (WAV, Ogg Vorbis).

| File | What it covers | Read when… |
|------|----------------|------------|
| `pieces-and-use.md` | The crate's modules and how the game calls them (playing, music, streams, creaks, backends). | wiring sound into the game or finding which module does what. |
| `mixing-rules.md` | The mixing rules (decibel law, gain, distance, pan, pitch, Doppler, low-pass, voice limit) and the buses; the concussion ring, the mission-start fade and the five-step bed switch. | changing how a sound is heard or which bus it uses, or how beds switch or a mission fades in. |
| `one-shot-limits.md` | The one-shot gate against floods of sounds and the gun reports. | changing how many one-shots sound at once or which report a gun plays. |
| `numbers.md` | Decode, mixer, stream and memory figures from the release build. | checking sound cost or budgets. |
| `event-mapping.md` | Which game event plays which sound, with the levels, pitches and places. | changing which event plays which sound or its level. |
| `crew-speech.md` | The crew's reports: queue rules, timeouts, interrupts, intercom filter. | changing how the crew speaks. |
| `tests.md` | The audio tests (unit, streaming, real data) and the play example. | running or adding sound tests. |
| `open-items.md` | What is still to check or fix in sound. | choosing sound work. |
| `vorbis-fallback.md` | Why a second Vorbis decoder is the fallback for one refused file. | touching the Vorbis decoding. |
