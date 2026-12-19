# Audio: numbers

## Numbers (release build, this development PC)

| What | Result |
|------|--------|
| Parse the table | 0.26 ms (stock, 264 records), 0.42 ms (OAE, 437) |
| Open the bank (table + index of ~19 000 files under `data/Sound`) | 25-45 ms |
| Decode every table sound | stock 187 files / 1007 s of audio / 93 MiB in 1.0 s (≈ 975× real time); OAE 269 files / 139 MiB in 1.3 s; GWX 219 files / 281 MiB in 2.2 s |
| Decode the menu music (Vorbis, stereo, 116-257 s) | 0.3-0.7 s (≈ 240-450× real time) — preload it on a worker |
| Mixer load, 48 kHz, looping 3D voices with Doppler, low-pass and resampling | 16 voices 0.7 %, 64 voices 3.2 %, 96 voices 4.6 % of one core |
| Device latency | 512-frame period accepted (5.3 ms at 96 kHz, 10.7 ms at 48 kHz) + the OS mixer |
| Stream decode (pump to the ring, release) | stock music 32 tracks, 2803 s: 7.5-9.7 s (about 290-370x real time); GWX 6 tracks 559 s in 1.6-1.9 s |
| MP3 (the gramophone file, 109.5 s) | whole-file decode 0.13-0.18 s (600-870x real time) |
| Music player, 180 s offline render with 3 situation changes (stock) | 0.8 s, zero underruns |
| Streaming ring | 4 s of stereo `i16` per stream (768 KiB at 48 kHz, 705 KiB at 44.1 kHz) |
| Memory | 16-bit samples: about 5.3 MiB per minute of 44.1 kHz stereo; budgeted cache |
