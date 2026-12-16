# Other global cfg tables: voice messages, ace scoreboard, localisation, OAE tuning file, environment

| | |
|-|-|
| **Status** | Confirmed for keys, counts, ranges and resolved links; Likely for use |
| **Provenance** | `data/Cfg/Message_{CH,NA,RA,SO,WA,WE}.cfg`, `UboatAces.cfg`, `Localization.cfg`, the OAE-only global tuning file in `data/Cfg` (its file name contains the original game's abbreviation and a number, not reproduced), `data/Env/Env.cfg`, and the matching sound folders of `assets/{stock,oae,gwx}`. Person names in `UboatAces.cfg` are not recorded. OAE tuning file: its key list and value ranges from the bytes (1 file, OAE only); every statement marked "its comment" (and the key groups' meanings) comes from the mod authors' comments in that data file, written in our own words (allowed by ADR 0024: what the mod sets, never how the original's code works). |
| **Files** | per set: 6 message files, `UboatAces.cfg`, `Localization.cfg`, `Env/Env.cfg`; OAE 1 tuning file. |

## Message_*.cfg: crew voice messages
Files by officer code: `CH` chief engineer, `NA` navigator, `RA` radioman, `SO` sonar operator, `WA`
watch officer, `WE` weapons officer (from the voice-file prefixes `ChE`, `NaO`, `RaM`, `SoM`, `WaO`,
`WeO`). Each `[Msg<n>]`:

| Key | Meaning |
|-----|---------|
| `MsgId` | n |
| `Priority` | 1 = most urgent ... 10 least (stock CH: critical flooding 1, heavy flooding 2, "we are taking damage" 5, low-crew warnings 10; WE torpedo impact 1) |
| `Timeout` | stock 20 (5 for short tube-status messages; the packs' weapons officer also 30): game minutes the message may wait to be said, then dropped silently (the observer, 2026-12-15, `notes/observed/presentation/crew-report-queue.md`) |
| `Param<k>=<n>` | slot k has n alternative sound names |
| `MsgOgg<kj>=<name>` | the sound name of alternative j in slot k (no extension; `;<prefix>_<K/P/S>_<name>.ogg` comment lines show the file); name `0` with comment "Number -> always put 0" marks a slot filled with a spoken number (bearing, depth) |

A message is the concatenation of one choice per slot: a contact report is "<Contact> <type> <closing
state> <Bearing> <number> <Short/Medium/Long range>" (`SO` msg 1: unknown/warship/merchant,
constant distance/closing/moving away). The range words are the `[ContactRange]` classes of
`Contacts.cfg` (`sim.md`). Counts stock: CH 10, NA 1, RA 2, SO 7, WA 2, WE 12 messages; OAE/GWX
CH 8 (some removed) and priorities rebalanced (e.g. NA message priority 3 -> 10, WA 3/4 -> 4/8, WE timeout 30 added).
Sound files: `data/Sound/Speech/<1..9>/<Prefix>_<K|P|S>_<name>.ogg` (German speech; nine voice folders
of about 1100 files each; English under `Speech_En/`), e.g. a stock `Not_enough_crew...` and `Single_contact`
file exist. Resolves the old open question: names do resolve to files under `Sound/`. The 9 voice
folders presumably match crew `VoiceIdx` (`crew.md`; Likely).

Message topics: crew shortage in engine rooms, damage, flooding levels, hull damaged, near critical
depth/too deep, current depth, enemy on collision course, contacts (radar/sonar/visual), depth charges,
enemy pinging/engaging/destroyer attack run, aircraft, new radio message, torpedo impact/missed, tube
loading/firing/empty/ready (tubes 1-6), men down on deck, medic, "under attack", "detected", "spotted", ramming.
The full per-set list (ids, priorities, timeouts, the OAE/GWX removals) and the phrases without a
recording: `../presentation/sound-and-voice.md`, "How messages map to lines". OpenSH parser:
`opensh_audio::speech::MessageTable`.

## UboatAces.cfg: historical ace scoreboard
`[INIT] Nb=<aces>` then `[ITEM<n>]` per ace: `Name` (a person's name), `NbVal` (number of dated
entries) and `Date<i> Month<i> Day<i> Tonnage<i>`: a dated list of tonnage per sinking event. Stock:
32 aces, 1001 entries (26 to 52 each), total tonnage 4 913 201, years 1939-1944, 95 entries with
tonnage 0; one ace has 10 of `NbVal` entries without dates. GWX identical; OAE 39 aces, 994 entries,
5 365 989 t. Likely use: the career's high-score comparison (the player's cumulative tonnage by date
against the aces); a table, no rules.

## Localization.cfg
Language index tables: `[Speech]` (0 = `data\Sound\Speech_En\`, 1 = `data\Sound\Speech\`), `[LipsSync]` (0 =
`data\Library\English\`, 1 = `...German\`), `[SingleMissions]`, `[MultiMissions]`, `[NavalAcademy]`
(language sub folder), `[NavalAcademyManual]` (0-2 = `NavalAcademyManual_en/ge/fr.log`), `[NbLang]
Nb`. Stock `Nb=2` (English, German) although the manual list has a French entry; OAE and GWX `Nb=3`
with entries 2 for the missions folders (`French\`). Language 0 is the English text/voice set; the
OAE/GWX `Main.cfg` keys `TextsLanguage`/`VoicesLanguage` are indexes into this table (Likely); the
player's own settings file also has `KeybLanguage` (`commands.md`, "Which file and the mouse flags").

## Environment: the SeaType link (`Env/Env.cfg`)
`SeaTypeImageDimX/Y=4320x2160` (world map of sea types), `LandIDX=255`, `DefaultSeaType=0`,
`SeaTypesNo=1`, `[SeaInfo01]` (valid 0101..1231, `SeaInf.raw`), and two palette tables keyed by sea type:
`[EnvColors]` and `[SkyColors]` with `SeaType00=...Atl.dat`, `SeaType80=...Med.dat`, `SeaType150=...Arct.dat`.
So sea type 0 = Atlantic colour set, 80 = Mediterranean, 150 = Arctic. This resolves the `.mis`
`SeaType` field (see `overview.md`). Terrain, music and loading-screen cfgs carry no rules
(`notes/formats/cfg.md`).

## OAE-only global tuning file
About 115 `key=value ;[range]` lines with no section header (the only `.cfg` with global keys),
documented by the mod authors' comment block (ADR 0024). Key groups (names are English sentences; not stock behaviour):
moonlight multiplier and cloudy-moon fraction; night light factors for clear/cloudy/overcast/rain;
moon-phase fog distances and visual fog factors; northern lights (on/off, brightness, interval,
duration, opacity, altitude zone); convoy lane spacing used when a convoy is rearranged (metres);
switches (underwater tile anomaly fix, voice commands, crash depth correction, crew visual correction,
time-compression damping for fast units: factor 0.5, speed 50 kt, 16 km inner circle, maximum 64 /
128 / 1024 compression, its switch `Switch TC fix on or off` 0.0, off); crash-depth randomisation per mission (5 %); depth-charge disturbance of
hydrophone and sonar (duration 60 s, effects per charge 3.0 / 0.3), near-surface and shallow-water sensor
effects, thermal layers by region (polar, season, tropical: depth offset, amplitude, spread, sensor impact
0.5-3.5, sound-deflection k-factors -0.015, -0.085, -0.040; its comments: a layer moves at
random every mean number of days, and the interior's ambient sound is lowered by up to 40 %
when passing a layer); night visual fog factors by fog range and moon (full moon 0–1, new
moon 0–3; its comment: used at night instead of `Sensors.cfg`'s visual fog factor, 0 = that
value); night fog distances by fog range and moon (`Night ObjectsRelativeZMax` full moon 0–1
0.35 / 0.30, new moon 0–3 0.25 / 0.20 / 0.15 / 0.09, "Impact new moon on ObjectsRelativeZMax"
1.0; its comment: used at night instead of the day's `ObjectsRelativeZMax` of the sky scene's
fog ranges, higher = more distant fog and longer detection, 0 = the day's value); the moon light
multiplier 3.2 stands outside the crew visuals switch (its comment: it sets how much
moonlight there is, not how far the crew detects; clear the multiplier, cloudy × the cloudy share 0.60, overcast, rain and
mist none); escorts that have run out of depth charges give up after 60
attacks for 2 hours; minimum depth under keel for crash dive 4 m; and a year-of-war factor on enemy
sensors (1939 1.0, 1940 1.0, 1941 0.9, 1942 0.8, 1943 0.5, 1944 0.3, 1945 0.1). OpenSH does not need
any of it for the stock target; it documents what the OAE mod pack expects an extended engine to
read (the stock engine ignores the file; our inference).

## Open questions
- Meaning of the K/P/S variants in voice file names and how a voice folder is chosen.
- Precise use of the ace table in the UI.
