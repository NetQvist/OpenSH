# Sensor detection coefficients: Sensors.cfg

| | |
|-|-|
| **Status** | Confirmed for keys and values; Likely for semantics (key names and file comments only) |
| **Provenance** | `data/Cfg/Sensors.cfg` of `assets/{stock,oae,gwx}` parsed and diffed (2026-12-11); the unit/meaning text is the comment written after each value in the file. Cross-read with `Sim.cfg` (`rules-sim.md`) and `notes/manual/sensors-and-radio.md`, `enemy-threats.md`. |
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
| `uses crew efficiency` | whether the operating crew's efficiency scales the sensor (see `rules-crew.md` for compartment efficiency) |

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
Manual check (`sensors-and-radio.md`): radar range scales 4500 m / 15000 m on the display; no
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
vision matters more). The two mods change the matching `Sim.cfg` values too (see `rules-sim.md`).
OAE additionally ships an extra global tuning file (night light, moon, thermal layers, depth
charge disturbance); see `rules-misc.md`.

## Open questions
- Exact formula combining `Sim.cfg` base times/sensitivity with these multipliers.
- Whether `range factor` multiplies a per-sensor max range stored in unit `.sns` files (`sns.md`).
