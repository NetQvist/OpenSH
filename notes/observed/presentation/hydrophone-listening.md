# Listening on the hydrophone: one background loop and what goes quiet

| | |
|-|-|
| **Provenance** | The observer, 2026-12-15 (account in words of play of the original stock game); checked against the data: the sound definition file (`notes/formats/sdl.md`) of all three sets. |
| **Confidence** | Likely (the observer's account; no values measured). The data check is Confirmed (bytes of stock, OAE and GWX). |
| **Code** | `opensh_gamesound::sound_map::heard_on_headphones`, `audio/ambience.rs`, `audio/headphones.rs`, `audio/loops.rs`, `audio/crew.rs`, `ambience::HYDROPHONE_FADE`. |

## The observer's account (2026-12-15)
1. One background loop plays at a time: above water, under water, interior or hydrophone.
   The hydrophone loop replaces the interior loop; switching cross-fades quickly and the old
   loop then stops.
2. While on the hydrophone these are muted: the own engine sound, the other ships' normal 3D
   engine noise (their hydrophone versions are heard instead), aircraft engines, hull
   splashes, music and the gramophone.
3. Crew speech continues, played flat (not placed in the room); sonar pings stay audible.

## What the data says
- The sound definition file maps `Ambient.Hydrophone` to `amb_Hydrophone.wav`,
  `Ambient.Interior` to `amb_SubmarineInterior.wav` (also `Ambient.Underwater` to
  `amb_Underwater.wav`, `Ambient.RadioRoom` to `Radio Room Telemetry.wav`), the same in all
  three sets. OpenSH plays the beds by these table names, so the files come from the data.
- Nothing in the data gives the cross-fade's length, the bed's level against the contacts
  or a mute list.

## Reading in OpenSH
Items 1–3 as stated: under the headphones the hydrophone bed is the only bed, faded in and
the others out over 0.25 s (*ours*), the old ones then stopped; the own boat's and other
units' loops stop (aircraft included), the music bus (music and gramophone) goes to 0; the
crew is heard on the direct channel without placement; pings, explosions, diving sounds,
creaks and sinking ships are untouched (the account names no change for the last four:
*ours*). The bed's level against the contacts stays our earlier choice (knob, lowered by up
to 70 % under the loudest contact). Values: `documentation/game/sound.md`,
`documentation/open-values.md`.
