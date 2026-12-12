# Audio, video and other images — ogg, wav, mp3, wmv, bik, bmp, dds, jpg

| | |
|-|-|
| **Status** | Likely (headers parsed for every file of each extension; meaning of the Bink header fields not confirmed) |
| **Provenance** | Header bytes of all files with these extensions in `assets/stock/data`, `assets/oae/data`, `assets/gwx/data`, read with inline Python. Layouts from the public specifications (Ogg/Vorbis, RIFF/WAVE, MPEG-1 audio, ASF/WMV, Windows BMP, DDS, JPEG marker syntax). A magic-number scan of every other extension found no media files hidden under another name. |
| **Files** | Stock / OAE / GWX: ogg 19189 / 10011 / 19230 (folder `Sound`); wav 223 / 329 / 269 (`Sound`); wmv 12 / 1 / 12 (`Movies`, `NavalAcademy`); bik 1 / 1 / 1 (`Movies`); mp3 1 / 1 / 1 (`Sound`); bmp 1 / 1 / 1 (`Env`); dds 0 / 0 / 1 (`Sea`); jpg 0 / 0 / 0. |
| **OpenSH parser** | WAV and Ogg Vorbis: `opensh_audio::pcm::decode` (own RIFF/WAVE reader, Vorbis via `lewton`); every file the sound table references decodes in all three sets (`real_audio_decode_all_table_sounds`). MP3: `opensh_audio::mp3` (`symphonia`, ADR 0018); streaming decode of Vorbis, MP3 and WAV in `opensh_audio::stream`. WMV, Bink, BMP, DDS: not yet. |

## Mismatches
None. Every file with one of these extensions has the magic bytes of its extension (Ogg `OggS`, RIFF `WAVE`, MP3 frame or ID3 tag, ASF GUID, Bink `BIK`, `BM`, `DDS `). No file of another extension carries media magic.

## Ogg (.ogg)
All files are Ogg containers with a Vorbis identification header as the first packet. No Opus or other codec found (only the first packet of each file was parsed; multiplexed or chained streams were not checked).

| Channels | Sample rate | Stock | OAE | GWX |
|---------:|------------:|------:|----:|----:|
| 1 (mono) | 44100 | 19155 | 10010 | 19162 |
| 2 (stereo) | 44100 | 34 | 0 | 68 |
| 2 (stereo) | 22050 | 0 | 1 | 0 |
| **Total** | | **19189** | **10011** | **19230** |

Nominal bitrate (Vorbis identification header field; no file reports 0 / unset):
- Stock: mono 70 kbit/s (19155 files); stereo 192 kbit/s (34).
- OAE mono: 70 kbit/s (8730), 60 (1054), 120 (54), 80 (54), 96 (94), 86 (21), 239 (2), 48 (1). OAE stereo: 171 kbit/s (1).
- GWX mono: 70 kbit/s (18765), 128 (273), 86 (69), 160 (18), 140 (9), 54 (8), 55 (6), 56 (2), 53 (4), 52 (4), 50, 48, 51, 96 (1 each).
- GWX stereo: 192 kbit/s (37), 128 (15), 160 (14), 350 (1), 499 (1).

## WAV (.wav)
All files are RIFF/WAVE, format tag 1 (PCM), no ADPCM, no float, no WAVE_FORMAT_EXTENSIBLE. The RIFF size field equals file size − 8 in every file (all 821 files).

| Format | Stock | OAE | GWX |
|--------|------:|----:|----:|
| PCM 16-bit, mono, 44100 Hz | 168 | 12 | 201 |
| PCM 16-bit, stereo, 44100 Hz | 16 | 0 | 17 |
| PCM 16-bit, mono, 22050 Hz | 32 | 300 | 39 |
| PCM 16-bit, stereo, 22050 Hz | 7 | 17 | 7 |
| PCM 16-bit, mono, 16000 Hz | 0 | 0 | 2 |
| PCM 8-bit, mono, 11025 Hz | 0 | 0 | 2 |
| PCM 8-bit, mono, 44100 Hz | 0 | 0 | 1 |

Extra chunks (count of files):

| Chunk | Stock | OAE | GWX | Note |
|-------|------:|----:|----:|------|
| `fmt ` | 223 | 329 | 269 | always present |
| `data` | 223 | 329 | 269 | always present |
| `LIST` | 0 | 34 | 3 | |
| `id3 ` | 0 | 34 | 0 | non-standard chunk id; likely tag metadata (content not recorded) |
| `bext` | 0 | 0 | 11 | broadcast-extension chunk |
| `junk` | 0 | 0 | 11 | padding |
| `fact` | 0 | 0 | 3 | |

## MP3 (.mp3)
One file per set, in `Sound`, the same size in all three (2097804 bytes). MPEG-1 Layer III, 44.1 kHz, stereo, no leading ID3v2 tag. The first frame header says 160 kbit/s, but the bit rate varies per frame: a frame walk over the bytes finds 4192 frames (2827 at 160, 864 at 128, 315 at 192, 155 at 112 kbit/s and a few at others), 109.505 s, the last frame ending exactly at the end of the file. `symphonia` decodes it to 109.48 s (about 1100 samples of encoder delay dropped), 44.1 kHz stereo, in 0.13-0.18 s (all three sets, identical). It sits in the folder `data/Sound/Gramophone/`, which the sound table record `Music.Gramophone` names as its `WaveName`.

## WMV / ASF (.wmv)
All files are ASF containers (header GUID matches; file-properties size equals file size in all 25 files).

| Folder | Video | Video fourcc | Audio tag | Audio | Files (stock / OAE / GWX) |
|--------|-------|--------------|-----------|-------|--------------------------|
| Movies | 768×576 | WMV3 | 0x0161 | stereo 44100 Hz | 2 / 1 / 0 |
| Movies | 1920×1080 | WMV2 | 0x0161 | stereo 48000 Hz | 0 / 0 / 2 |
| NavalAcademy | 1024×768 | WMV3 | 0x0161 | stereo 44100 Hz | 10 / 0 / 10 |

- Stock and GWX share the 10 `NavalAcademy` files (same sizes). OAE's single file equals one stock `Movies` file.
- Durations range from about 13 s to about 386 s (file play-duration field).
- The 768×576 and 1920×1080 movies are the only ones with a different video fourcc (WMV3 vs WMV2).

## Bink (.bik)
One file per set, in `Movies`, revision byte `i` (0x69) in all three. The size field (bytes 4–7) equals file size − 8 in all three.

| | Stock | OAE | GWX |
|-|------:|----:|----:|
| File size | 9555464 | 22760076 | 41836060 |
| Value at offset 8 | 1619 | 6943 | 6968 |
| Values at offsets 20 and 24 | 256, 256 | 256, 256 | 256, 256 |

The meaning of the offset 8 value (probably a frame count) and of offsets 20/24 is not confirmed. Width and height have not been identified; the 256/256 pair is not necessarily the video size.

## BMP (.bmp)
One file per set, `Env`, same size in all three (9332280 bytes). Windows BITMAPINFOHEADER (40-byte DIB), 4320×2160, 8 bits per pixel, BI_RGB (uncompressed), pixel data at offset 1078 (54-byte file header plus a 1024-byte palette of 256 entries). File-size field matches.

## DDS (.dds)
GWX only, one file in `Sea`: 87528 bytes, 124-byte header, 512×256, 10 mip levels, FourCC `DXT1`, pixel-format flags 0x4 (FourCC). The size equals the header plus the full DXT1 mip chain (8-byte blocks, minimum one block per level), so the file holds the full mip chain.

## JPEG (.jpg)
No `.jpg` files in any data set.

## Stock vs OAE vs GWX
- Ogg: all three sets are Vorbis. Stock is almost all mono 44.1 kHz at 70 kbit/s nominal. OAE has a single 22.05 kHz stereo file and mono files at 48–239 kbit/s nominal. GWX has the most files and the widest bitrate spread, with stereo files at 128–499 kbit/s.
- WAV: all 16-bit PCM except 3 GWX files at 8-bit. OAE is mostly mono 22.05 kHz. GWX adds 16 kHz and 11.025 kHz files and the `bext`, `junk` and `fact` chunks.
- WMV: GWX adds two 1920×1080 WMV2 movies at 48 kHz; the rest are the same as stock.
- MP3, BMP, BIK: one file each, identical in size across the three sets except the Bink file (different size in each set).
- DDS: only in GWX.

## Open questions
- Ogg: are there chained or multiplexed Ogg streams in any file? Only the first packet was checked.
- WAV: the `id3 ` chunk in 34 OAE files: what does it carry (tag metadata, cue data) and is it needed by the loader?
- WAV: the 8-bit PCM and 16 kHz files in GWX: are they used by the game or only present?
- Bink: meaning of the offset 8 value and of offsets 20/24; the video size and frame rate need to be identified before a decoder can be specified.
- WMV: which movie tracks are referenced by the game and which are unused (only the file list is known)?
- DDS: which texture uses the `Sea` DDS file and does the engine need DXT1 only, or also other FourCCs?
- MP3: single file in each set (Likely the gramophone track, `Music.Gramophone` in the sound table); when the original plays it is not observed.
