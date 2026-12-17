# Simulation constants: Sim.cfg, Contacts.cfg, CrewAI.cfg, AirStrike.cfg, effects

| | |
|-|-|
| **Status** | Confirmed for the keys, values and units annotated in the files; Likely for how the engine uses them (inferred from key names, the units written in the file comments, and `notes/manual/`) |
| **Provenance** | `data/Cfg/{Sim,Contacts,CrewAI,AirStrike,Effects,EventCamera,Label}.cfg` and the `SIM.CFG` / `Airstrike.cfg` copies of `assets/{stock,oae,gwx}` read as bytes and diffed key by key (2026-12-11). Manual cross-checks: `notes/manual/officer-orders.md`, `notes/manual/torpedo-attacks.md`, `notes/manual/sensors-and-radio.md`. No outside documentation. |
| **Files** | one copy per data set of each file below. Case variants: OAE and GWX name the sim file `SIM.CFG` (stock `Sim.cfg`); OAE `AirStrike.cfg`, GWX `Airstrike.cfg`. |

Syntax: `notes/formats/cfg.md`. Sensor coefficients: `sensors.md`. Index: `overview.md`.

## Sim.cfg (stock values; every key has a unit/range comment in the file)

| Section | Key | Stock | Unit / range (file comment) | Meaning (our note) |
|---------|-----|------:|-----------------------------|--------------------|
| `[Mech]` | `Waves amplitude` | 0.5 | [0,1] | scale of the sea-wave motion applied to ships/boat (Likely; OpenSH loads it but does not apply it: `documentation/simulation/sea.md`, "Sea") |
| `[Mech]` | `Waves attenuation` | 0.03 | >= 0 | wave motion damping with depth or speed (Unknown which) |
| `[AI Cannons]` | `Max error angle` | 3 | deg | aiming error of AI-controlled cannons |
| `[AI Cannons]` | `Max fire range` | 6000 | m | AI cannon engagement limit |
| `[AI Cannons]` | `Max fire wait` | 12 | s | longest pause between AI shots (Likely) |
| `[AI AA guns]` | `Max error angle` / `Max fire range` / `Max fire wait` | 5 / 1000 / 7 | deg / m / s | same for AI anti-aircraft guns (both sections used by OpenSH's AI gunnery: `documentation/simulation/guns.md`, "Guns"; OAE 4°/20 000 m/6 s and 5°/2500 m/4 s, GWX 3°/31 000 m/6 s and 5°/3500 m/6 s) |
| `[AI detection]` | `Lost contact time` | 15 | min | how long an AI unit keeps hunting a lost contact (Likely) |
| `[Visual]` | `Detection time` | 0.5 | s, "min detection time" | shortest time to detect by eye |
| `[Visual]` | `Sensitivity` | 0.01 | (0..1) | comment: at (sensitivity x max range) the detection time doubles |
| `[Visual]` | `Fog factor` / `Light factor` / `Waves factor` | 1.0 each | >= 0 | global multipliers on fog, light and sea-state effects on visual detection; the file's range is `>= 0`, not 0..1 (stock 1.0 each; fog OAE 0.8, GWX 1.25; light OAE 1.3, GWX 2.0), so a set can be below or above 1 |
| `[Visual]` | `Enemy surface factor` | 400 | m2 | reference silhouette area; a larger target is seen earlier (Likely) |
| `[Visual]` | `Enemy speed factor` | 15 | kt | reference speed for the speed bonus |
| `[Radar]` | `Detection time` / `Sensitivity` / `Waves factor` / `Enemy surface factor` | 1 / 0.01 / 1.0 / 5.0 | s / (0..1) / >= 0 / m2 | radar equivalent (OAE and GWX waves factor 0.9; OpenSH reads waves into the radar's sea term, times `Sensors.cfg` `Radar waves factor` (0 in every set); detection time and sensitivity are read but not applied, the echo is a per-sweep chance) |
| `[Hydrophone]` | `Detection time` / `Sensitivity` / `Height factor` / `Waves factor` / `Speed factor` / `Noise factor` | 1 / 0.03 / 0 / 0.5 / 15 / 1.0 | s / (0..1) / m / >= 0 / kt / >= 0 | hydrophone equivalent |
| `[Sonar]` | `Detection time` / `Sensitivity` / `Waves factor` / `Speed factor` / `Enemy surface factor` / `Lose time` | 20 / 0.03 / 0.5 / 20 / 200 / 30 | s / (0..1) / >= 0 / kt / m2 / s | active sonar (ping interval or integration time, and how long before an echo is dropped; Likely) |

Reading: each sensor has a base detection time, a sensitivity that sets the range fraction at
which the time doubles, weather multipliers, and a reference target size/speed. The per-sensor
coefficients in `Sensors.cfg` multiply into this (see `sensors.md`).

## Contacts.cfg (stock)

| Section | Key | Stock | Unit | Meaning |
|---------|-----|------:|------|---------|
| `[ContactSettings]` | `Display Range To Opportunity Radio Contacts` | 300 | km | radio contacts of opportunity are shown only inside this range |
| | `Display Range To Important Radio Contacts` | 1500 | km | same for important (headquarters-relayed) contacts |
| | `Decay Time For Important Radio Contacts` | 172800 | s (2 days) | lifetime of an important contact marker |
| | `Decay Time For Opportunity Radio Contacts` | 32400 | s (9 h) | |
| | `Decay Time For Imprecise Sensor Contacts` | 600 | s | e.g. hydrophone bearing-only contacts (Likely) |
| | `Decay Time For Precise Sensor Contacts` | 60 | s | \1(the navigation map drops a lost contact after this when it ever had a current fix, after the imprecise time otherwise: our reading; OAE and GWX the same values) |
| | `Single/Small/Medium/Large Contact Min Size` | 1 / 3 / 7 / 13 | units | group-size classes used for the contact report text ("single contact", "multiple contacts" in `Message_RA`); the menu strings name the classes in all three sets: 4255 `Ship`, 4256 `Small Convoy`, 4257 `Convoy`, 4258 `Large Convoy`, 4260 `Warship`, 4261 `Task Force` (the three `en_menu.txt`, read 2026-12-14; pairing the words with the size keys is our reading, Likely) |
| `[ContactRange]` | `Short` / `Medium` / `Long` | 1000 / 3000 / 20000 | m | a contact is "short range" below 1000 m, "medium" below 3000 m, "long" below 20000 m; these are the three range words of the voice reports (`misc.md`) |
| `[ContactSpeeds]` | `Merchant`, `Warship` (incl. U-boats), `Air`, `Convoy` | `0.1,8,12,35` / `0.1,8,19,35` / `0.1,8,19,35` / `0.1,8,12,35` | kt | thresholds: below value 1 stationary, below 2 slow, below 3 medium, below 4 fast, above the last very fast |

## CrewAI.cfg (stock) and the manual

| Key | Stock (m) | Meaning |
|-----|----------:|---------|
| `Cannon range 1 / 2 / 3` | 1000 / 3000 / 5000 | close / medium / long range limit for the deck-gun crew |
| `AA guns range 1 / 2 / 3` | 500 / 1000 / 1500 | same for flak |
| `Cannon Selection Range` | 8000 | max range at which the crew picks a contact |
| `AAGuns Selection Range` | 2000 | |
| `Recomended Torpedo Range` | 2000 | range the weapons officer recommends firing at |
| `Recomended Deck Guns Range` | 2000 | |

Manual comparison (`notes/manual/officer-orders.md`): deck gun Short 1000 m, Medium 3000 m, Long "maximum 8000 m";
flak Short 500 m, Medium 1000 m, Long "maximum 2000 m". **Agrees**: short and medium limits equal
`range 1` and `range 2` for both gun kinds, and the manual's "maximum" equals the *Selection Range*
(8000 / 2000). **Differs / open**: the third limit in the data (5000 / 1500) is not the manual's
long range; the long order evidently means "up to the selection range" and `range 3` is used for
something else (Unknown; maybe accuracy bands). OpenSH reads the orders so in every set:
short / medium `range 1 / 2`, long and firing at will the selection range
(`documentation/simulation/guns.md`, "Crew orders").

## AirStrike.cfg (stock)

The file begins with a comment block that documents the algorithm of an "air strike session":
(1) find air bases in range of the target zone from their aircraft maximum range; (2) compute air
coverage by side (allies/axis/neutral); (3) per base: count aircraft able to strike at that range
and conditions, derive a coverage factor from the aircraft range, with a 10 km radius detection
area around the boat; multiply by the current strike probability against that side, a night
factor, the base's competence and a close-to-base factor; roll the probability; (4) possibly add
more aircraft for a large target. Keys (all `[AirStrikeSettings]`):

| Key | Stock | Unit | Meaning |
|-----|------:|------|---------|
| `Maximum Aircraft Range` | 2500 | km | bases farther than this never launch |
| `Poor` / `Novice` / `Competent` / `Veteran` / `Elite Airbase Modifier` | 0.2 / 0.35 / 0.5 / 0.7 / 1 | factor | multiplier by air base (or carrier) rating, 5 levels |
| `Night Modifier` | 0.5 | factor | strike probability at night |
| `Default Air Strike Probability` | 10 | % | base chance per session |
| `Enemy Air Strike Probability Increase on Radio Messages Sent` | 30 | % points | added when the player transmits |
| `Friendly Air Strike Probability Increase on Contact Report Sent` | 50 | | added for the player's side when a contact report is sent |
| `Enemy Air Strike Probability Increase on Player Detection` | 50 | | added when the enemy detects the boat |
| `Atenuation Factor` | 10 | | step by which an increased probability falls back to default each session |
| `Logic Steps Between Air Sessions` | 10 | steps; comment: 10 x logic interval (90 s) | so a session every 15 minutes of game time |

Direction finding (the stock readme, `readme EMEA EN.txt` §5.6, read 2026-12-15): the
Allies' long-range direction finding is simulated in the dynamic campaign; radio messages
sent during a patrol make the AI send air patrols to the suspected area of the message
source. Reading (ours): the radio increase above is that mechanism, and its aircraft search
where the message was sent while the increase lasts.

Link to missions (our note): the five rating names match the five values of `.mis` `CrewRating`
0..4 (see `overview.md`, resolutions).

## Effects.cfg, EventCamera.cfg, Label.cfg (rendering/event helpers, no game rules)

- `Effects.cfg`: `[WaterDroplets] DifractionCoef=0.03 WaterSpeed=3 MaxBlurMipMap=4`, `[BlurEffect]
  MaxBlurMipMap=4`, `[Glare] LOD0Factor=0.7 LOD1Factor=0.7 LOD1=3` (no unit comments).
- `EventCamera.cfg` `[TorpedoImpact]`: `ShakeMagnitude=0.02 ShakeFrequency=30 ShakeDuration=2
  BlurIntensity=0.01 BlurDuration=1` (camera shake/blur when a torpedo hits; seconds Likely;
  how OpenSH reads the magnitude and blur: `../../formats/controllers/dat-effects-reader.md`).
- `Label.cfg`: per runtime category (`Ship`, `Submarine`, `Airplane`, `Gun`) extra controller names
  to attach (`EventLaunchShip`, `NetUnit`, `EventLaunchPlane`, `EventLaunchBomb`, `NetGun`);
  `[-SETTINGS-] Check=Yes`. Network/event hooks, not rules.

## Stock vs OAE vs GWX

Both mods keep every key (0 added/removed) and only retune values.

| File | OAE changes | GWX changes |
|------|-------------|-------------|
| Sim | 22 values: waves amplitude 0.7, attenuation 0.06, AI cannon range 20000 m / wait 6 s / error 4 deg, AI AA range 2500 m / wait 4, lost-contact 30 min, visual fog 0.8 / light 1.3 / waves 0.8 / surface 100, hydrophone sensitivity 0.04 / waves 0.95 / speed 20 / noise 0.5, sonar time 12 s / sensitivity 0.01 / waves 0.96 / speed 15 / surface 100 | 19 values: AI cannon range 31000 m / wait 6, AI AA range 3500 / wait 6, lost-contact 30, visual fog 1.25 / light 2.0 / surface 350, hydrophone like OAE with waves 0.75, sonar time 10 s / sensitivity 0.01 / waves 0.6 |
| Contacts | 13 values: radio display ranges 200 / 500 km, decay important 28800 s, opportunity 21600 s, size classes 4/8/16, ranges 8000 / 16000 m, speeds lowered (merchant 0.1,5,9,12; air 0.1,50,100,150) | 10 values: display ranges 250 / 750 km, same decays and size classes, ranges 8000 / 16000, air speeds 0.1,50,100,150 |
| CrewAI | all six ranges raised (cannon 2000/4000/9000, flak 1000/2000/3000), selection 10000 / 4000, torpedo 5000, deck gun 10000 | cannon 1500/5000/10000, flak 1000/3000/4000, selection 15000 / 6000, torpedo 5000, deck gun 15000 |
| AirStrike | range 1500 km, modifiers 0.1/0.2/0.35/0.7/1, night 0.3, default 30 %, increases 20/10/40, sessions every 100 steps | range 2000 km, modifiers 0.2/0.6/1.4/2.4/3.0 (above 1: a good base is more dangerous than stock's best), night 0.2, default 35 %, increases 25/50/40, 20 steps |
| Effects, EventCamera, Label | identical | identical |

The speed bands in the mods show that an "Air" speed band of 8/19/35 kt (stock) is not meaningful for
aircraft (OAE/GWX change it to 50/100/150), i.e. the stock thresholds are leftovers (our note).

## Open questions
- Whether `Waves attenuation` damps by depth or by speed (OpenSH assumes depth, `exp(−0.03 d)` per metre: `documentation/simulation/sea.md`, "Sea"); exact formula combining `Sim.cfg` and
  `Sensors.cfg` coefficients (see `sensors.md`).
- Third CrewAI range limit.
- Units of the effect/camera floats.
