# Sensor detection coefficients: Sensors.cfg

| | |
|-|-|
| **Status** | Confirmed for keys and values; Likely for semantics (key names and file comments only) |
| **Provenance** | `data/Cfg/Sensors.cfg` of `assets/{stock,oae,gwx}` parsed and diffed (2026-12-11); the unit/meaning text is the comment written after each value in the file. Cross-read with `Sim.cfg` (`sim.md`) and `notes/manual/sensors-and-radio.md`, `notes/manual/enemy-threats.md`. |
| **Files** | `data/Cfg/Sensors.cfg` in all three sets (stock 3303 bytes, 1 section `[SensorParameters]`). |

## Layout

One section, six sensor families x 12 keys = 72 keys. Every key is `<Family> <aspect>=value`;
the file comment ranges are `[>=0]` for coefficients, `[>0]` for decay time, `[true or false]`
for the crew flag. Families (in file order): `Visual`, `Radar`, `Hydrophone`, `Sonar` (comment:
"Sonar active"), `Radar Warning`, `Radio DF`.

| Aspect key | Meaning (comment / our note) |
|------------|------------------------------|
| `range factor` | multiplier on the sensor's nominal range (per sensor/unit data elsewhere) |
| `fog factor`, `light factor`, `waves factor` | how strongly fog, light level and sea state change detection (0 = no effect, 1 = full) |
| `speed factor` | how strongly the *own* speed affects the sensor (hydrophone: own noise) |
| `aspect` (Radio DF: `enemy aspect`) | how strongly target aspect/size matters |
| `enemy speed` | how strongly the target's speed matters |
| `noise factor` | effect of noise (hydrophone only is non-zero) |
| `sensor height factor` | effect of the sensor's height above water (visual only) |
| `already tracking modifier` | detection-probability bonus once the contact is held ("most accurate, once a contact is detected it will lose it very hard" for Visual) |
| `decay time` | seconds over which the already-tracking bonus decays |
| `uses crew efficiency` | whether the operating crew's efficiency scales the sensor (see `crew.md` for compartment efficiency) |

## Stock values

| Family | range | fog | light | waves | speed | aspect | enemy speed | noise | height | tracking mod | decay (s) | crew eff. |
|--------|------:|----:|------:|------:|------:|-------:|------------:|------:|-------:|-------------:|----------:|:---------:|
| Visual | 0.5 | 1 | 0.8 | 0.8 | 0 | 0.9 | 0.2 | 0 | 0.5 | 600 | 200 | false |
| Radar | 1 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 10 | 150 | false |
| Hydrophone | 1 | 0 | 0 | 0.2 | 0.5 | 0 | 0 | 0.5 | 0 | 20 | 150 | true |
| Sonar | 1 | 0 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 20 | 150 | true |
| Radar Warning | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 30 | true |
| Radio DF | 1 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 2 | 30 | false |

Reading: only the visual sensor depends on fog, light, own height and target speed; the radar and
sonar depend on target aspect only; the hydrophone alone depends on sea state, own speed and
noise; the warning receiver and direction finder are plain range detectors with a short memory
(30 s). The visual "already tracking" bonus (600) is 30-60 times the others: once seen, a ship
is very hard to lose by eye. The radar/visual `uses crew efficiency=false` means these two are
not scaled by the compartment crew bars (stock), the hydrophone and active sonar are (Likely).
Manual check (`notes/manual/sensors-and-radio.md`): radar range scales 4500 m / 15000 m on the display; no
coefficient is printed there, so no numeric comparison is possible.

## Stock vs OAE vs GWX
Only 7 keys differ in each mod, with identical structure:

| Key | Stock | OAE | GWX |
|-----|------:|----:|----:|
| Visual fog factor | 1 | 1.0 | 1.1 |
| Visual light factor | 0.8 | 5 | 5.0 |
| Visual sensor height factor | 0.5 | 0.4 | 0.4 |
| Visual uses crew efficiency | false | true | true |
| Radar uses crew efficiency | false | true | true |
| Hydrophone noise factor | 0.5 | 0.4 | 0.4 |
| Radio DF uses crew efficiency | false | true | true |

Both mods make four sensors depend on crew efficiency and raise the light factor strongly (night
vision matters more). The two mods change the matching `Sim.cfg` values too (see `sim.md`).
OAE additionally ships an extra global tuning file (night light, moon, thermal layers, depth
charge disturbance); see `misc.md`.

**No direction-finding sets** (read 2026-12-15, text search of every `.sns`, `.cfg` and
`.txt` and the sensor libraries in all three sets): every unit sensor file has the slot
`;RadioDF` `[Sensor 5]` (node `D01`), and in every one `LinkName=NULL` (stock 36 files, OAE
64, GWX 79); the sensor libraries' `SensorType`s are 0-4 (no type for a direction finder,
`../../formats/controllers/dat-weapons-sensors.md`). So the `Radio DF` factors above have no
set to act on: no unit of any set carries a direction finder. The stock readme
(`readme EMEA EN.txt` at the root of the stock and OAE sets, §5.6 "Radio Communications")
places the Allies' long-range direction finding in the dynamic campaign: radio messages
sent on patrol make the AI send air patrols to the suspected area of the message source
(the air sessions, `sim.md` "AirStrike.cfg").

## Periscope detection (what the data says)
Searched 2026-12-12 in all three sets: every `.cfg`, `.sim`, `.sns`, `.eqp`, `.zon`, `.val`,
text and menu file for periscope, mast, feather and visibility keys, and the visual sets of
the sensor libraries (decoded `SensorData` / `obj_Sensor` controllers of
`data/Library/Sensors.dat` and `AI_Sensors.dat`, read with OpenSH's own parser in a
temporary test). Findings:

- **No periscope-specific detection value exists**: no periscope size, exposure, feather,
  wake-visibility, raise time or detection-probability key in any file of any set. The enemy
  sees a periscope only through the generic visual terms above and in `Sim.cfg` `[Visual]`
  (`sim.md`): detection time, sensitivity, fog/light/waves, `Enemy surface factor`
  (reference area: stock 400, OAE 100, GWX 350 m²), `Enemy speed factor` 15 kt, aspect, enemy
  speed weight, sensor height. A smaller reference area makes small targets visible farther:
  against the same small target OAE's range is twice stock's (square root of the area ratio,
  our model), GWX's about the same as stock (Likely: OpenSH's reading of the keys).
- **`AI_Sensors.dat` `AI_Visual`** (the set 476 unit `.sns` `O` nodes link; `notes/formats/sns.md`):
  `MaxRange` stock 8000, OAE 9000, GWX 17000 m; **`MinHeight` stock 0, OAE and GWX 0.1** (m;
  the acoustic sets use the same pair as target heights, so read as the lowest target height
  the AI's eyes see: a periscope head under 0.1 m above the water is invisible in the mods;
  Likely). OAE adds `AI_Visual_Air` (16000 m); GWX `AI_Visual_Air`, `_S`, `_L` (the name has a
  trailing blank) and `_Med` (16000 m each, `MinHeight` 0). `MinSurface` and `Sensitivity` are
  0 in every visual set.
- **`Sensors.dat`** (the boats' own sensors): `Periscope` `MaxRange` 6000 / `PreciseRange`
  5000 m in stock and OAE, 5000 / 4500 m in GWX; `SweepPeriod` 30 s, `Surface` 150, no sweep
  arc. `Visual` (the bridge watch): stock 8000 / 6000 m, sweep 15 s; OAE 16000 / 15500 m,
  sweep 5 s, `SweepArc` 15, `ProbInsideArc` 10; GWX 16000 / 15000 m, sweep 8 s, arc 15, 10.
  These are the player boat's watch, not the enemy's; `SweepPeriod` reads as how often the
  watch scans (Likely), `ProbInsideArc` as a detection chance inside the arc (Unknown units).
- **Periscopes per boat**: both an attack and an observation periscope on every playable boat
  (`Basic.cfg` slots `AttackPeriscope=0`, `ObservationPeriscope=1` in all four `[SUBMARINEn]`
  sections; `.sns` `O02`/`O03` → `Periscope`; `Zones.cfg` zones `PeriscopeAttack`,
  `PeriscopeObservation`, 40 hit points, not destructible).
- **Commands** (`Commands_en.cfg`, all sets): `Rise_periscope` (PgUp), `Rise_whole_periscope`
  (Ctrl+PgUp), `Lower_periscope` (PgDn), `Lower_whole_periscope` (Ctrl+PgDn), `Stop_periscope`
  (no key), and the observation periscope's five (Insert, Ctrl+Insert, Delete, Ctrl+Delete):
  the periscope moves in steps or all the way and can be stopped part way.
- Manual (`notes/manual/attack-stations.md`, `notes/manual/enemy-threats.md`): small attack head hard to
  see, large observation head; a raised periscope is the easier to see the higher it stands,
  so keep it low (the Papenberg meter) and up no longer than needed; an alert watch easily
  spots periscopes at close range.
- OAE and GWX: the packs' patch settings file at the data root (data, the executable patch's
  settings): the periscope view blurs above `Val18` kn (OAE 5.0, GWX 4.5) and the periscopes
  are lowered above `Val19` kn (OAE 7.5, GWX 7.0); night visibility × `Val2` (0.5 both). The
  OAE documents give the patch defaults 4.5 and 7 kn (`../mods/oae-behaviour.md`).

OpenSH's model and its guesses: `documentation/simulation/sensors-periscopes-acoustic.md`, "Periscopes". It was
calibrated by the observer's rule of thumb (2026-12-12, from play; not data); the analysis
team's rule (twoteam/answers_round4_detect.md, AI 2.14: only the masts above the water, by
their box's width, no feather) replaced that calibration on 2026-12-18 (the precedence rule,
`instructions/sources.md`); the rule of thumb stays in `../observed/combat/night-escorts.md`.
Round 5 (twoteam/answers_round5_detect.md AI 2.14 (A)) widened it: every raised mast's whole
model box over the height its tip stands above the higher of the eye's band and the tower's
top, the record's `MinSurface` subtracted (0 for the eyes, 0.03–1.5 m² for stock's escort
radars, as read by the analysis team). The light table is chosen once per mission by its
`SeaType` through `Env.cfg` `[EnvColors]` (`SeaType00`/`80`/`150` → `EnvColors_Atl`/`_Med`/
`_Arct.dat` in all three sets, read by us), not by position (AI 2.6 (D, A)).

Conformance round (twoteam/ai_escorts_spec_two_team.md 2.2, 2.6, 2.7, 2.8 (A), 2026-12-18):
the enemy's eyes and the escorts' radar have no horizon (before: 3570 m × (√eye + √top) and
4120 m × (√aerial + √top)); hulls between an enemy eye and the boat block the look; the enemy's
sonar keeps a contact 3 s and slips at round ÷ `Lose time` (before: kept 30 s); a hunting
escort regains a lost boat faster near its reckoned position. The detection model's
decision stands: the specification wins over the earlier fitted values (the precedence rule,
`instructions/sources.md`); the observations stay in `../observed/combat/night-escorts.md`.
`active_sonar_holds_the_boat_inside_two_kilometres` (observed rule of thumb: active sonar
reliably holds the boat inside about 1500–2000 m): before, gained at 1500 m in 270 s and held
to 2100 m (the test counted a fix up to 30 s old); now gained in 48 s and held 33 % of the run
from 1500 to 2000 m, regained 7 times, last at 1852 m; the test now asserts the spells.

Round 7 (twoteam/answers_round7_weapons_detect.md r5detect AI 2.4, 2.5, 2.14 (A), 2026-12-18):
other lights fall off as d ÷ (d + 20 m) from the light to the target's centre and weigh ½
by their own upright axis (before: flat inside the radius); a fire aboard is no term of its
own (we take its lights 40 m from her centre, × 0.67; before × 1); a ship's or boat's gun
with a muzzle effect lights her 1, falling 0.1 a second; the seen area takes the main model's
box, a ship's superstructure again from the `.sim` draught line and a boat's tower box
stacked from her draught line (before: the silhouette's height, 2.5 m for a surfaced boat);
the escorts' radar sees a surfaced boat by that same area in its own band (before: length ×
2.5 m); the player's hand on the hydrophone turns it through a dead arc at 3× the sweep's rate
(before: along the sectors, a dead-arc bearing at the nearest edge). The star shell's burst
height (300 m) is our guess, needed by the distance term. The observations stay as recorded
in `../observed/combat/night-escorts.md`.

## Open questions
- Exact formula combining `Sim.cfg` base times/sensitivity with these multipliers.
- Whether `range factor` multiplies a per-sensor max range stored in unit `.sns` files (`notes/formats/sns.md`).
- What `SweepPeriod`, `SweepArc`, `ProbInsideArc` and `Surface` of the boats' sets do; whether
  the AI's ships are capped at the `AI_Visual` `MaxRange` (OpenSH caps every AI lookout at it, by the two-team specification 2.1).
