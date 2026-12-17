# Sound, speech and music — content catalogue

| | |
|-|-|
| **Status** | Likely (counts, names, languages and the config mapping are Confirmed from bytes and from `Cfg/Localization.cfg`; the meaning of the `K`/`P`/`S` speech variants is our inference, no audio was listened to) |
| **Provenance** | Directory walks of `data/Sound` in `assets/{stock,oae,gwx}`, Ogg/WAV headers (channels, rate, last granule position for duration), name statistics, the sound-definition table (`notes/formats/sdl.md`), `Cfg/Message_*.cfg`, `Cfg/Localization.cfg`, `Cfg/crew_config_*.cfg`, `Sound/Music/music.cfg`, `Library/<lang>/Phrases_Voice_*.dat`. Done 2026-12-11. No community documentation. |
| **Files** | `data/Sound`: stock 19 415 files (438 MB), OAE 10 343 (359 MB), GWX 19 502 (769 MB). |

Formats: [notes/formats/sdl.md](../../formats/sdl.md), [notes/formats/media.md](../../formats/media.md) (Ogg/WAV/MP3 headers),
[notes/formats/cfg.md](../../formats/cfg.md).

## Folder structure

| Path | Stock | OAE | GWX | Content |
|------|------:|----:|----:|---------|
| `Sound/*.wav` (top level) | 211 | 317 | 257 | effects, ambience, engines, weapons, UI-like cues (see below) |
| `Sound/<abbr>.sdl` | 1 | 1 | 1 | the sound-definition table (264 / 437 / 307 records) |
| `Sound/Menu/` | 12 `.wav` | 12 | 12 | front-end UI sounds |
| `Sound/Music/` | 34 `.ogg` + `music.cfg` | 1 `.ogg` + cfg | 42 `.ogg` + cfg | dynamic music |
| `Sound/Gramophone/` | 1 `.mp3` | 1 | 28 `.ogg` + `.mp3` | the on-board gramophone |
| `Sound/Speech/<1..9>/` | 9 911 `.ogg` | 10 010 (+2 files at `Speech/` root) | 9 914 (+2) | crew speech, **German** |
| `Sound/Speech_En/<1..9>/` | 9 244 `.ogg` | **absent** | 9 246 (+2) | crew speech, **English** |

Totals: `.ogg` 19 189 / 10 011 / 19 230; `.wav` 223 / 329 / 269 (including the 12 menu sounds);
`.mp3` 1 each; `.cfg` 1 each (music). Speech totals about 19 155 mono files in stock. Ogg
Vorbis is mono 44.1 kHz for all speech; music is stereo 44.1 kHz.

## Speech: language, voice, role, mode

`Cfg/Localization.cfg` lists the language folders: `[Speech]` `0=Speech_En` (English),
`1=Speech` (German); `[LipsSync]` `0=Library\English\`, `1=Library\German\`; `[NbLang] Nb=2`
(French exists only in other data such as GWX menus, not in speech: GWX has no French speech
folder).

### Folder = voice
Both language trees have nine sub-folders `1`..`9`. Every folder is one **voice actor**: the
files with the same name differ between folders (by file hash: 9 distinct recordings for each of the 1 101 phrases present in all German voices
and for 1 011 of 1 045 English phrases; 3 English phrases have 6 and 1 has 3 distinct recordings,
the rest are present in fewer than 9 voices). `Cfg/crew_config_*.cfg` `VoiceIdx` (1..6 in stock, up to 6 in the mods)
selects the voice for a crew member; voices 7-9 are unused by the stock crew configs. The
German tree has the same 1 101 names in every voice folder (voice 4 has 2 extras; stock German
union 1 103); the **English tree is uneven**: voices 1, 4, 7 have 1 015 files, voices 2, 5, 8 have
1 044 and voices 3, 6, 9 have 1 023 (three actor pools repeated, union 1 045). So each English
voice folder lacks some phrases the others have (96 German phrases have no English file,
10 English-only `Ono_*` files exist). `Library/<Language>/Phrases_Voice_<n>.dat` is the lip-sync
timing table for voice n (9 files per language, 277 KB English / 364 KB German each; 994 /
1 091 phrase names per file, matching the `.ogg` names to within a few dozen names; viseme
timing tuples follow each name; read as (time, mouth shape) pairs from time 0, shape 8 the
closed mouth, layout in `notes/formats/controllers/README.md`, "Lip-sync reading"; names are
`<voice>\<speech file stem>`). The head model's `Speech` controller points at
`Data/Sound/Speech/` as base folder; the language folder is substituted from the config (our inference).

### File naming: `<Role>_<Mode>_<Phrase>.ogg`
- `<Role>` (3 letters), phrase counts in the stock German `Speech/1` folder:

| Role code | Counts (files) | Reading (our note) |
|-----------|---------------:|--------------------|
| `ChE` | 348 | chief engineer: engine/speed orders, damage reports, depth, flooding, planes, batteries, fuel |
| `WeO` | 270 | weapons officer: tubes (1-6) loading/ready/empty, firing, torpedo results, guns, periscopes, targeting solution, battle-stress exclamations |
| `SoM` | 164 | sonar man: contacts, bearings, sweep sectors, ship type (merchant/warship/unknown), ranges, hydrophone state, depth charges |
| `WaO` | 125 | watch officer: deck/flak gun orders, aircraft/ship spotted, re-supply, docking, escort |
| `RaM` | 123 | radio man: contact reports, messages sent/received, radar state, ranges |
| `NaO` | 61 | navigator: course plotting, depth under keel, weather, collision course, ranges |
| `Ono` | 12 | onomatopoeia/ambient voices: `Cheers`, `Coughing`, `Groans`, `Laughter`, `Screams`, `Sighs` (2 each; English has 4-6 each = 31) |

- `<Mode>` is one of `K`, `P`, `S` and is **the same phrase set three times** for `ChE`
  (116/116/116 phrases), `RaM` (41/41/41), nearly so for the others. Evidence for the reading
  (our note, Likely, not heard): `S` lacks the shouting/battle phrases (`WeO_S` has 85 phrases vs
  `WeO_P` 95; `S` has `SoM_S_Muffled_whispers`, `K` has `SoM_K_Background_crew_talking`), and
  `P` has extra panic phrases (`SoM_P_Crew_din_clamour`, `SoM_P_Groaning`, a `WeO_P` set with
  `God_help_us`, `Oh_my_God`, `Were_going_to_die!!!`). So **`K` = calm/normal, `P` = pressured
  (battle/panic), `S` = silent running (whispered)**. The Message configs' comment lines
  mention both `_P_` and `_K_` for the same kind of message, so the choice is by state, not
  fixed per message.
- `<Phrase>` is the English wording of the line with underscores, e.g. a command acknowledgement
  `Yes_Sir`, `Ahead_Full`, `Hard_to_port`, `Surface_the_boat`, `Firing_tube_3`, `Tube_2_ready_sir`.
  German files use the **same English-worded file name** (only the audio is German).
- Numbers are spoken by concatenating digit files `0`..`9` plus **`<n>_end`** variants (the digit
  with falling "end of sentence" intonation) and filler words (`hundred`, `thousand`, `meters_sir`,
  `degrees`, `knots`, `degrees_to_port`...). Each of `ChE`, `SoM`, `RaM` has 20 digit files per
  mode.

### Counts per language (unique names across the nine voices)
| Set | German `Speech` | English `Speech_En` | Notes |
|-----|-----------------|---------------------|-------|
| Stock | 1 103 names, 9 911 files | 1 045 names, 9 244 files | `ChE` 348 vs 337, `WaO` 125 vs 81, `Ono` 12 vs 31 |
| OAE | 1 112 names, 10 010 files | none | 11 new `WaO`/`WeO` names (we'll/we're/we've contractions written with `_` instead of an apostrophe) |
| GWX | 1 104 names, 9 914 files | 1 045, 9 246 | identical to stock plus 1 `ChE_S` phrase and 1 extra file per tree |

The 2 files at the root of `Speech` (and in GWX `Speech_En`) in OAE/GWX are loose extra clips
outside the voice folders (`SoM_K_IncomingTorpedo`, `WaO_K_SmokeHorizon` (OAE spells it `Smoke_Horizon`): mod-added phrases for
two new situations, not in the nine voice folders); the speech volume is 4.0 h (English) and 4.9 h
(German) of audio in stock, about 157 MB and 117 MB. OAE `.ogg` speech has more bitrate variety
(48-239 kbit/s) than stock's uniform 70 kbit/s.

### How messages map to lines
- `Cfg/Message_<CH|NA|RA|SO|WA|WE>.cfg` hold crew **messages**: sections `[Msg<n>]` with `MsgId`,
  `Priority` (1 = most urgent; seen 1-10), `Timeout` (game minutes; 20, 5, the packs 30), then parameter slots
  `Param<k>=<count>` followed by `MsgOgg<k><j>=<phrase>` entries: slot k is a word of the spoken
  sentence and `j` chooses between alternatives, e.g. a sonar report is
  `Param0 ∈ {Single_contact, Multiple_contacts}` + `Bearing` + number digits + `Param3 ∈ {Short_range, Medium_range, Long_range}`.
  The value is the phrase part of the file name (role and mode are, by our inference, prepended by the engine; the
  `;` comment under each line shows the full example file name). Messages per file in stock:
  `CH` 10, `NA` 1, `RA` 2, `SO` 7, `WA` 2, `WE` 12 (OAE/GWX: the same file names, 20/17 params
  for `SO`/`WE` instead of 18/12).
- Order acknowledgements (`ChE_K_Ahead_Full`, `Hard_to_port`, `Crash_dive`, ...) are not in the
  Message files; they follow the command names in `Cfg/Commands_*.cfg` (names such as
  `Ahead_Flank` exist as both a command and a phrase). No explicit table was found
  (Open question).
- **Messages per set** (priority / timeout, from the bytes, Confirmed): stock `CH` 0-9 (crew
  shortage 10, taking damage 5, critical flooding 1, heavy 2, flooding 3, hull damaged 2,
  critical depth 2, too deep 2, current depth 10), `NA` 0 (collision course 3), `RA` 0-1 (radar
  contact, new message: 4), `SO` 0-6 (depth charges 3, contact 4, pinging 3, enemy ship
  engaging 3, destroyer attack run 3, two shorter contact forms 5), `WA` 0-1 (sighting 4,
  aircraft engaging 3), `WE` 0-11 (impact 1, missed 2, tube loading/firing/empty/ready 2 with
  5 s timeouts, men down and medic 1, under attack / detected / spotted 2, ramming 3). OAE and
  GWX (identical to each other): `CH` 4 and 5 (heavy and light flooding) removed, `SO` 3
  replaced by a sweep-direction message, `NA` 0 10, `WA` 1 8, `WE` priorities one lower
  (impact 2, the rest 3, ramming 2) and 30 s timeouts for men down / medic / under attack /
  detected / spotted.
- In the tube messages slot 0's alternative `j` is tube `j` (alternative 0 is the unnumbered
  line; `WE` 3 has an empty alternative 0): the alternatives are chosen by a value, not at
  random (Likely).
  OAE and GWX fill `WE` 3's alternative 0 with `Torpedo_in_the_water`: the unnumbered form of
  "firing", which supports reading that line as our own torpedo running (Likely).
- Phrases with no voice line anywhere in the data (all sets, both languages, from the
  file names): a submarine sighting (`WaO` has only `Ship_spotted` / `Aircraft_spotted`), the
  battery and oxygen/CO2 levels, fuel, a torpedo running other than `Torpedo_in_the_water`,
  a speed order (only `Current_speed` + digits + `knots`), "rudder amidships", snorkel up/down
  (only `Snorkel_depth`), the sound man's "medium speed" / "very fast" (only `Moving_slow` /
  `Moving_fast`). An incoming torpedo has a mod-only line (`SoM_K_IncomingTorpedo` at the
  speech root, OAE/GWX).
- The two root files are named by no message file, command file, string, sound table or
  other text file of OAE or GWX (searched as text and bytes); the engine likely builds the
  name from role, mood and phrase. OAE spells the smoke line `Smoke_Horizon`, GWX
  `SmokeHorizon`. OAE's 11 "new" `WaO`/`WeO` files are apostrophe-free duplicates
  (`We_re_under_attack_sir` beside `We're_under_attack_sir`); the message files name the
  apostrophe spellings, which OAE has too, so no line is lacking its table entry. OAE's menu
  strings 4613-4615 ("follow the escort", "docking") have matching `WaO` lines.
- **Escort and docking lines** (checked 2026-12-12 in stock, OAE and GWX): all three
  packs, stock included, carry four watch-officer phrases in every voice set and mood:
  "The escort is ready, sir" (menu string 4612), "We must follow the escort, sir" (4613),
  "We'll follow the escort, sir" (4614) and "We're docking, sir" (4615); stock's and OAE's
  menu strings hold the same four texts. The data names no trigger (no message file,
  command file or script cites them), so when they play is unknown. By their wording they
  belong to a harbour departure or arrival under an escort (escort ready, follow it, docking).
  The observer (2026-12-12, from play) does not remember hearing them in stock, and stock does
  not stage escorts in or out of port, so they are probably unused there (mod territory).
  OpenSH implements no trigger for them until the data defines one.
- `Main.cfg` `VoicesLanguage=0` / `TextsLanguage=0` (OAE, GWX; stock has no `Main.cfg`) is
  index 0 of `Localization.cfg` = English (OAE ships only English menu text, which fits).
  OAE has no `Speech_En`, so English voices there are silent (Likely).
- Every phrase the message files name has a recording for its officer in some voice set and
  mood, with these holes (Confirmed, real-data test `real_audio_message_table_phrases`): the
  German stock tree has "Enemy ship engaging us" only for `WeO` (message `SO` 3 names the
  sound man; English has it for `SoM`, pressed mood only); GWX's English tree lacks three
  phrases its own message table adds (`SoM` muffled whispers, two `WeO` panic lines).
- How OpenSH maps reports to lines (our choices, `documentation/audio.md` "Crew speech"):
  text and voice come from one report; priority and timeout from the message that offers
  the line's first phrase in the officer's file, else orders 3 / 6 s and other reports 5 /
  20 s; orders without a phrase are answered with `Yes_Sir`.
- Mission and message text for the campaign radio is text (`Campaigns/.../messages_*.txt`), not
  voiced.
- Menu strings for the sound settings page live in `Menu/<lang>_menu.txt` (id 954 = "Speech").

### Coverage of digits and moods (stock, from the file names)
- Digit files (`0`..`9`, `<n>_end`) exist only for `ChE`, `SoM` and `RaM`; `WaO` and `WeO` have
  none in any voice set, although `Message_WA.cfg`'s sighting message has a number slot
  after `Bearing`. How the original speaks that bearing is Unknown (OpenSH leaves the number
  out).
- The English voice sets are not complete per mood: e.g. set 1 has 89 `ChE_K_*` files against
  116 `ChE_P_*` (no calm `Crash_dive`, flooding or critical-depth lines; `SoM_K` lacks
  `Enemy_is_pinging_us_sir`), so a player of these lines needs a mood fallback. The German
  sets have 116/116/116.

## Sound-definition table (`.sdl`)
Organised as a hierarchy of dotted names; leaf records name a `.wav` in `Sound/` (or, once, a
`.ogg` path). Top-level groups and their leaves in stock (total 264 records, 43 folder nodes,
221 leaves):

| Group | Leaves | What |
|-------|-------:|------|
| `Ship.*` | 64 | per ship class 5 entries (`Cargo`, `Corvette`, `Destroyer`, `Liberty`, `OilTanker`, `Passenger Ship`, `AircraftCarrier`, `NBB_KGeorgeV`, `NCL_Dido`, `NPT_`, `NF_boat`, the large-warship class...): engine, propeller, `_hyd` (hydrophone view) and `_mix` variants, plus `Sink`, `Sink_hyd`, two propeller hydrophone loops |
| `Particles.*` | 42 | explosions/impacts/muzzle flashes `P01`..`P25` with `_hyd` (underwater) variants, bullet sparks, lightning (`P21_@Lightning01` … `P24_@Lightning04` → `Thunder_1` … `Thunder_4`, the sky scene's `Flash` effects: `../../formats/storm.md`), dust |
| `Menu.*` | 33 | arrows, back, check on/off, click, confirm, echo-sounder ping, outline, scroll, mute/unmute, typewriter, `Menu.Periscope.*` (6), `Menu.TDC.*` (13: TDC knob/pistol/speed/range/salvo sounds), `Menu.Music` |
| `Submarine.*` | 16 | dive in, dive siren and sequence, wake, splash wave, tanks blow/flood, surfacing, torpedo door and push, wave lap, engine (`UB9.*` 5: diesel exterior/underwater, electric, diving, surfacing) |
| `Air.*` | 15 | per aircraft type (B-24, Catalina, Hurricane, Stuka incl. siren, Messerschmitt, Sunderland, Swordfish): normal and damaged |
| `Ambient.*` | 12 | harbour, hydrophone, interior, ocean skyline (two), radio room, rain (two), shipyard, ship sirens, underwater, wind |
| `Interior.*` | 12 | clock, electric sparks, glass breaks 1-4, pipe break, steam, water burst, playlist |
| `Animations.*` | 8 | fanfare, crowd (three), shipyard saw/sander, seagulls |
| `Torpedo.*` 4, `Collisions.*` 3 (ship impact, anti-submarine net inside/outside), `Sonar.*` 3 (ping and coat variants), `Music.*` 3, `Fire.*` 2, `Weapons.*` 2, `Effects.Blur` 1, `Speech.Voice` 1 |

`Loop=1` for 119 of the 264 stock records, `Is3D` for 128 leaves, `Category` mostly 4
(generic); category 0 = music, 3 = speech, 5 = fire (our note). The top-level `.wav` files
split (stock 211): 30 `*_hyd`, 11 `*_mix`, 29 `P##_*` particle sounds, 10 `amb_*`, 7 `anm_*`, 14
`TDC_*`, 6 `periscope_*`, 13 `Submarine*`, 8 seagull files, 4 `Thunder`, 4 `Creaks_Level1..4`
(pressure creaks by depth/damage level), the rest ship/aircraft/misc. Suffix `_hyd` = the
same event heard through the hydrophone (muffled); `_mix` = a mixed version for a ship class;
`_int`/`_ext` = inside/outside the boat.

### Stock vs OAE vs GWX
OAE: 437 records (+174 names: aircraft, vehicles, harbour workers, trains, rain, depth-charge
and bomb "shake/scream/breathe" cues, many `Particles.*`, a `Land` group, `7DD_Engine`/`9DD_Engine`),
317 top-level WAVs (mostly 22.05 kHz mono); GWX 307 records (+43: `Air`, `Ship`, `Particles`),
257 WAVs. 74 OAE records name a file that is not in the set.

## Music (`Sound/Music`, `music.cfg`)
`music.cfg` defines a **state machine**: `[GENERAL]` `CertainityTime=1`, `MinDuration=20`,
`FadeTime=2` (seconds), and `[STATES]` with 8 states, each with a `Tracks=<n>` list:

| State | Stock tracks | OAE | GWX |
|-------|-------------:|----:|----:|
| `BEGIN` (intro) | 3 (`Intro_1..3`) | 1 | 1 |
| `NORMAL` (patrol) | 5 (`Stalker_1..5`) | 1 | 1 |
| `BATTLE` | 6 (`Battle_1..6`) | 1 | 1 |
| `TENSION` | 5 | 1 | 1 |
| `HIGH TENSION` | 5 | 1 | 1 |
| `VICTORY` (loop) | 3 | 1 | 3 |
| `DEFEAT` (loop) | 2 | 1 | 2 |
| `JOY` | 3 | 1 | 1 |

The data names no trigger for any state. The situations that pick each set are from the
two-team specification (twoteam/behaviour_spec_two_team.md 8.4 (A); how each situation is
recognised A?): Battle while the boat attacks, after a failed attack and under attack on the
surface; Tension down to 15 m and High Tension deeper while hunted or attacked submerged; Joy
after a successful attack (a target destroyed); Victory for a mission ended with its goals met,
Defeat for every other end; a new set waits for `MinDuration` raised to at least `FadeTime` +
4 s, only Victory and Defeat cut in (after about 4 s). (The 15 m switch of the two tension moods
is the observer's, 2026-12-14, above.) Where the specification disagrees with an earlier OpenSH
reading (Joy never chosen, Victory after a sinking, High Tension cutting in) the specification
is built. OAE's eight states all name `Empty.ogg`, which OAE does not ship (silence); GWX's
`JOY` is `Happy_Times_4`.
Extra stock files outside the states: `Menu_Master LOOP` (main menu) and `Credits_Master LOOP`
(credits); 34 `.ogg` stereo 44.1 kHz, 0.84 h, 68 MB. OAE reduces the playlist to one track
(`Menu_Master LOOP` only is shipped, a 22.05 kHz file). GWX adds `Going_Down`, `Happy_Times_1..4`,
`Empty` and a few renamed copies (42 files, 1.19 h). Gramophone: stock/OAE one `Gramophone1.mp3`
(160 kbit/s MP3); GWX 28 stereo `.ogg` numbered `001`..`028` (1.56 h, 82 MB), presumably the gramophone playlist (the `.sdl` has a `Music.Gramophone` leaf whose `WaveName`
is just a name without extension, and an `Interior.Playlist` folder with a `DepthCranks` leaf whose
wave is `none`; mods also ship `Gui/Layout/Gramophone` button art).

## Ambience in the data
Ambient loops are top-level WAVs referenced from `Ambient.*`: harbour, hydrophone background,
ocean "skyline" (heavy and light), rain (global and local), submarine interior, shipyard, underwater,
wind (1 file), ship sirens (5), seagulls (7), thunder (4), creaks (4), crowd (3), shipyard tools.
Per-boat engine sounds are the `Submarine.UB9.*` and (OAE) `7DD_Engine`/`9DD_Engine`.

## Open questions
- Whether `K`/`P`/`S` really are calm/pressured/silent and what chooses them.
- Which officer's `VoiceIdx` speaks for which role; the configs name no role per officer.
  Every named man of the 36 rosters of each set carries one (1..6, every rank: 1 861 men, none
  0; checked 2026-12-15). OpenSH's reading
  (2026-12-15): the man at the role's post, the officers by their post `Index` (5 watch
  officer, 3 / 13 / 8 chief engineer, navigator, weapons officer, `../rules/crew.md`) and
  the radio room's two men (radio man, sound man). Stock VIIC tier 1 so gives voices 1, 1,
  3, 4 and 5, 6; OAE 6, 1, 3, 2 and 5, 6; GWX 6, 4, 3, 2 and 5, 6 (real-data test
  `real_sound_events_officers_speak_in_their_roster_voices`).
- What `Torpedo_in_the_water` (`WeO`) announces: our own torpedo running (OpenSH's reading) or
  an incoming one; the user's observation of the original would settle it.
- How the original plays a message's `Priority`/`Timeout`: answered in part by the observer
  (`notes/observed/presentation/crew-report-queue.md`: a list per officer, priority first,
  timeout in game minutes); still open: the list's size and how a repeated report is merged.
- The table mapping order commands to speech files and the mapping from `Category` values and
  `Priority` to the mixer; how the engine picks among the three recordings of the same phrase.
- Whether voice folders 7-9 are chosen by the random-name generator or only by mods.
- Where the 6-96 missing phrases are replaced (German/English holes).
