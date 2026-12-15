# Backgrounds, wind, music mood, crew voices and ship engines

| | |
|-|-|
| **Provenance** | The observer, 2026-12-14 (account in words, comparing OpenSH with play of the original stock game); checked against the data: the sound definition table (`.sdl`, `notes/formats/sdl.md`), `Music/music.cfg` (`notes/formats/music-cfg.md`), the ships' and interiors' `.dsd` files (`notes/formats/dsd.md`), `Cfg/Message_*.cfg`. |
| **Confidence** | Likely (the observer's account; no values measured). The data checks are Confirmed (bytes of all three sets). |
| **Code** | `opensh_gamesound::{ambience, music}`, `audio/ambience.rs`, `audio/loops.rs`, `unit_sounds::Lod`, `opensh_audio::speaker`. |

## The observer's account (2026-12-14)
1. The radio room has its own background loop.
2. The music's mood follows the game situation (harbour, normal patrol, under depth charges
   …); going deeper than about 15 m switches between the two tension moods.
3. The wind comes and goes in gusts with a shifting pitch, starts only above about 5 m/s and
   gets louder in steps.
4. Backgrounds cross-fade smoothly from one to the next (bridge → underwater → inside →
   hydrophone); the hydrophone background gets quieter as the contacts get louder.
5. Two crew voices may sound at once; no queue; no intercom sound on the voices.
6. Ship engines switch from the close-up to the distant sound at about 30 m.

## What the data says
- Radio room: every set's table has `Ambient.RadioRoom` (stock and GWX: non-3D loop, volume
  76; OAE: 3D, volume 65 ± 0.1, pitch ± 0.5). No other file names it (searched every data
  file of the three sets), so the engine picks it by name.
- Music: `music.cfg` names the eight situations and gives only `CertainityTime` 1 s,
  `MinDuration` 20 s and `FadeTime` 2 s; nothing says when a situation applies or for how
  long.
- Wind: one record `Ambient.Wind` (one file; stock volume 91, no pitch or volume
  variation; OAE radii 100–1200, GWX 10–200). No gust, threshold or step values anywhere.
- Backgrounds: the table has no fade field (`Delay` is 0 for every bed); category 2 groups
  the ocean, light ocean, hydrophone, interior and underwater beds.
- Crew voices: `Speech.Voice` (category 3, `WaveName` "ignored") carries no voice count;
  the message files give each message a priority and a timeout (stock 20, tube messages
  5; game minutes: `crew-report-queue.md`, the observer, 2026-12-15, who describes the
  waiting lists there).
- Ship engines: every stock ship model's `ShipSound` controller has `LodDistance` 30
  (merchant, destroyer and corvette models read) beside a `_mix` source: the distance at
  which the separate engine, propeller and wake sources give way to the combined `_mix`.
- Distance cut-out: the table's `MinRadius` / `MaxRadius` per sound (ships 6–20 / 1000 m).
- Creak pacing: the interiors' command-room `.dsd` (`NSS_Uboat2/7/9/21`) carries a
  `SoundPlaylist` `Interior.Playlist.DepthCranks` naming `Creaks_Level1..4` with
  `PlayMode` 0 and `RandomDelay` 0 (OAE's VIIC: 10); no depth thresholds or intervals.

## Reading in OpenSH
Items 1, 3, 4 and 6 follow the account with the data's records and `LodDistance`; item 2
follows the state of the game with the config's timing; item 5 takes two voices and no
intercom filter from the account and keeps the data's timeouts; only alarm calls (priority
1) cut in (ours, to keep the crash dive's call immediate). The values are listed in
`documentation/game/sound.md` and `documentation/open-values.md`.
