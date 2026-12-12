# music.cfg — music playlists per situation

| | |
|-|-|
| **Status** | Confirmed for the structure (all three files parse; counts below); Likely for the three timing values and for "one playlist per situation" (inferred from the names); Unknown for the playback order within a playlist and for the loop rule (nothing in the file says). |
| **Provenance** | The three `data/Sound/Music/music.cfg` files read as bytes (stock, OAE, GWX), the file names in the same folder, and the music file lengths from decoding. No documentation, no binary analysis. |
| **Files** | One per data set, in `data/Sound/Music/`, next to the music `.ogg` files. Plain text in the shared INI dialect (`cfg.md`): CRLF, `;` comments, no non-ASCII bytes. Stock 1 440 bytes. |
| **OpenSH parser** | `opensh_formats::music::MusicConfig`; played by `opensh_audio::music::MusicPlayer` (`documentation/audio.md`). Real-data test `real_audio_music_config`. |

## Layout

Three kinds of section:

| Section | Keys | Meaning |
|---------|------|---------|
| `[GENERAL]` | `CertainityTime` (sic), `MinDuration`, `FadeTime` — numbers, seconds | Stock 1, 20, 2. Likely: the time a new situation must hold before the music follows it (debounce), the minimum time a piece plays before another situation may replace it, and the cross-fade length. Names only; not observed in play. |
| `[STATES]` | `States=N`, `State1` .. `StateN` — situation names | Stock 8: `BEGIN`, `NORMAL`, `BATTLE`, `TENSION`, `HIGH TENSION` (with a space), `VICTORY`, `DEFEAT`, `JOY`. Each name is also the name of a later section. |
| `[<state name>]` | `Tracks=N`, `Track1` .. `TrackN` — file names | Playlist of the situation. File names are relative to `data/Sound/Music/` and may contain spaces (`Victory_1_Master LOOP.ogg`). |

Stock playlist sizes: BEGIN 3 (`Intro_*`), NORMAL 5 (`Stalker_*`), BATTLE 6 (`Battle_*`),
TENSION 5 (`Tension_*`), HIGH TENSION 5 (`High_Tension_*`), VICTORY 3, DEFEAT 2, JOY 3 — 32
tracks, all present as Ogg Vorbis (stereo, 44.1 kHz; 2 803 s of music in total). Two more
files in the folder are not in the config: the menu track (`Menu_Master LOOP.ogg`, played
through the sound table record `Menu.Music.Track1`) and the credits (`Credits_Master LOOP.ogg`).

Unknown keys and sections do not occur. A `Tracks` count that disagrees with the listed
`TrackN` keys does not occur either; the parser follows the keys.

## Names and what they suggest (Likely)

- The situation names read as: mission start, patrol, combat, a contact/danger rising
  (`TENSION`, then `HIGH TENSION`), mission won, mission lost, and a celebration. How the
  game decides which one applies is not in the file.
- File names ending in ` LOOP` (the victory and defeat pieces, the menu track, the credits)
  are the pieces meant to repeat; all others carry no marker. OpenSH loops those until the
  situation changes and plays the others once, then picks the next track of the playlist.
- `_Mix` / `_Master` in the names are production stages, no meaning for playback.

## Stock vs OAE vs GWX

| | Stock | OAE | GWX |
|-|-------|-----|-----|
| `[GENERAL]` | 1 / 20 / 2 | same | same |
| States | 8 | same 8 | same 8 |
| Header | none | comment line `;GW MINIMAL MUSIC MIXER` | same |
| Playlists | as above | all 8 states have the single track `Empty.ogg` (the real names stay as comments); `Empty.ogg` itself is missing from the OAE music folder, which holds only `music.cfg` and the menu track (2 files) | 5 of the 8 states, BEGIN, NORMAL, BATTLE, TENSION, HIGH TENSION: `Empty.ogg` (a 31 kB file, present); the other 3: VICTORY `Happy_Times_1..3`, DEFEAT `Going_Down`, `Going_Down_2_Master LOOP`, JOY `Happy_Times_4` |

`Empty.ogg` is a silent placeholder: the mod packs switch situation music off by pointing a
playlist at it. OpenSH skips tracks named `Empty` and tracks that do not resolve to a file;
a situation with nothing playable leaves the current music running (our choice).
GWX also has a duplicate menu file (`Menu_Master_LOOP.ogg`, underscore) that nothing names.

## Open questions
- What exactly `CertainityTime`, `MinDuration` and `FadeTime` do (only the names and values are known).
- Whether the original shuffles or plays the playlist in order, and whether it starts the next piece before the old one ends.
- How the game chooses the situation (needs observation of the original in play).
