# Data checker (`opensh-inspect check`)

`opensh-inspect check` reads a data set, or a stack of layers, with the readers the game uses and
reports what in it points nowhere, lies out of range, could read differently elsewhere, breaks its
record layout, or replaces a lower layer. Each report says what OpenSH does with the data. The
checker changes nothing; it runs headless and never opens a window.

```
cd src
cargo run -p opensh-inspect -- check --data ../assets/stock
cargo run -p opensh-inspect -- check --data ../assets/stock --mod ../my-mod --strict
cargo run -p opensh-inspect -- check --data ../assets/gwx --json > report.json
cargo run -p opensh-inspect -- check --rules
```

| Option | Meaning |
|--------|---------|
| `--data <root>` | The base data root (a folder with `data/`); defaults to `OPENSH_DATA`. Several are layered in order. |
| `--mod <layer>` | A mod layer on top, as many as wanted, the last one wins. Each layer's overrides are reported (group "Overrides"). |
| `--json` | One JSON object instead of text: `exit`, `counts` (findings per rule) and `findings` (`level`, `path`, `line`, `rule`, `message`). |
| `--strict` | Warnings count as errors (for a mod's own gate). |
| `--rules` | Lists every rule with its level and a summary, and checks nothing. |

## Output and exit codes

One line per finding, sorted by path, line and rule, then a summary line:

```
warning  data/Cfg/Sensors.cfg:16  port-padded-flag  [SensorParameters] Visual uses crew efficiency=false has blanks before its comment; OpenSH reads false, a stricter reader may read this differently
info     data/Sound/Music/music.cfg  ref-music-tracks  situation `FIGHT` names no tracks; OpenSH keeps the music already playing
0 errors, 1 warnings, 1 info
```

The path is the virtual path in the layers (`data/...`); the line is given where the finding has
one (settings files). Controllers name the node they sit on, or its id where the file has no name
for it (a `.sim` controller sits on a node of the model beside it).

| Level | Meaning |
|-------|---------|
| `error` | OpenSH loses something the data clearly wants: an air group that never flies, a mission that does not load. |
| `warning` | OpenSH recovers (and says how), but the data does not do what it seems to say, or reads differently elsewhere. |
| `info` | Worth knowing, nothing lost. |

| Exit | Meaning |
|------|---------|
| 0 | Clean: info at most. |
| 1 | Warnings (no errors). |
| 2 | Errors (with `--strict`: any warning). |
| 3 | The data could not be opened: no root given, a root that is not a folder, or no `data/` files. |

## Rules

Each rule is a pure function over the parsed data in `src/crates/opensh-inspect/src/check/`, one
file per group (`refs.rs`, `ranges.rs`, `portability.rs`, `packs.rs`, `overrides.rs`); `walk.rs`
reads the files once (on every core) and hands each to the rules that apply. The lookups use the
game's own catalogues: the unit and land catalogues (`opensh-sim`), the texture resolver and the
library index (`opensh-assets`), the air groups (`opensh-campaign`).

### References

| Rule | Level | Reports | OpenSH |
|------|-------|---------|--------|
| `ref-air-group-class` | error | A base's or carrier's air group squadron (`SquadronNClass`, count above 0) naming no aircraft class. | The squadron never flies. |
| `ref-equipment-table` | warning | A ship or boat class without its `.eqp`. | Mounts nothing on it. |
| `ref-radar-boat-type` | warning | A `Basic.cfg` electronics entry (`[EQUIP4..6] Name<k><j>`) without its `Sub<k><j>`, or a `Sub` naming a boat type no `[SUBMARINE<n>]` defines. | Fits the entry to no boat; a boat type the item does not list gets the item's first set. |
| `ref-mission-class` | warning | A mission or campaign unit (`[Unit]`, `[Group.Unit]`, `[RndGroup.RndUnit]`) whose class is in no unit or land folder. | Leaves the unit out. |
| `ref-mission-unreadable` | error | A mission file the mission reader refuses. | Does not load the mission. |
| `ref-trigger-name` | warning | An event naming a trigger the mission does not define (names match exactly). | The event never runs. |
| `ref-texture` | warning | A model's material texture that is embedded nowhere and in no folder the texture resolver searches. | Draws the material without it. |
| `ref-equipment-link` | warning | An `.eqp` `LinkName` that is no library root object and no model file. | Mounts nothing there. |
| `ref-music-tracks` | info | A music situation that names no tracks. | Keeps the music already playing. |
| `ref-file` | warning | A file the data names that no layer supplies: a music track (`Empty` placeholders aside), a terrain map (`TerMaps.cfg` `File`), a sky colour table (`Env.cfg` `SeaType<n>`). | Skips it. |
| `ref-country` | warning | A unit `Origin` without a roster folder (`data/Roster/<Origin>`). | The roster settings of that country are missing. |
| `ref-key-command` | warning | A dial's or clickable object's (`Dial`, `Focusable3DObj`) `Command` that no `Commands_*.cfg` defines (case and blanks for `_` ignored, as the interior matches them). | The control does nothing. |
| `ref-animation-nodes` | warning | A clip that an `ExtAnimCtl` of the same model names and whose tracks drive no node below the controller's node. | The clip moves nothing. |

### Out of range

| Rule | Level | Reports |
|------|-------|---------|
| `range-zone-hit-points` | warning | A damage zone (`Zones.cfg`) with `HitPoints` 0 or less. |
| `range-flooding-time` | warning | A damage zone with `FloodingTime` 0 or less. |
| `range-zone-count` | warning | 256 or more damage zones in `[Zones List]` (*reference*: the zone limit). |
| `range-sweep-period` | warning | A revolving sensor (`SensorData`, `Revolving`) with `SweepPeriod` 0 or less; OpenSH sweeps with its default period. |
| `range-spawn-interval` | info | A random group with `DelayMinInterv` 0 or less: one attempt at the start, no repeats. |
| `range-columns` | warning | A random group with `ColumnsNo` 0 or less; OpenSH forms one column. |
| `range-gun-angle` | warning | A gun (`wpn_Cannon`) whose `Range.angle` (the elevation of its longest range) is 90 degrees or more. |
| `range-shell-speed` | warning | A gun with `shell_speed` 0 or less; OpenSH uses its own muzzle speed. |
| `range-rounds-per-slot` | warning | A boat's `MaxAmmoPerSlot` (`[SUBMARINE_AMMOLIMITS<n>]`) 0 or less; OpenSH sets no slot limit. |
| `range-aircraft-speed` | warning | An aircraft whose `[Unit] MaxSpeed` or flight model `max_speed` is 0 or less. |
| `range-engine-rpm` | warning | A moving unit (`max_speed` above 0) whose engine `eng_rpm` is 0 or less. |
| `range-map-zoom-fraction` | warning | A fractional map zoom level (`Maps.cfg`, `TerMaps.cfg` `ZoomLevels`). |
| `range-map-zoom` | warning | A map zoom level of 0 or less, or not a number. |
| `range-max-particles` | warning | A particle stream (`ParticleGenerator`, `FastParticleGenerator`) with `MaxParticles` 0 or less. |
| `range-side` | warning | A unit `Side` other than 0, 1 or 2. |
| `range-crew-rating` | warning | A unit `CrewRating` outside 0..4. |
| `range-empty-arc` | warning | A sensor bearing window with equal ends (`BearingMin` equal to `BearingMax`), which OpenSH reads as covering nothing (`simulation/sensors-radar.md`). |

### Portability

Data that OpenSH reads one way and a stricter reader could read another. The messages say what
OpenSH reads.

| Rule | Level | Reports |
|------|-------|---------|
| `port-padded-flag` | warning | A `true`/`false`/`yes`/`no` value padded with blanks before its `;` comment (OpenSH trims them). |
| `port-long-line` | warning | A settings line of 11,018 characters or more (*reference*); OpenSH reads it whole. |
| `port-comment-first` | warning | An `.eqp` file whose first section header follows a comment line. |
| `port-arc-north` | info | A sensor bearing window written across north (`BearingMin` above `BearingMax`), which OpenSH reads the short way. |
| `port-repeated-section` | warning | A section name used twice in one file; OpenSH adds the keys to the first, a later key wins. |
| `port-long-name` | info | A mission unit name of 32 characters or more (*reference*); OpenSH shows it whole. |

### Malformed records

Every controller of every container file (`.dat .sim .zon .dsd .val .cam .anm`) is decoded with the
shared decoder (`opensh_formats::controllers::decode`); its diagnostics become findings, each with
what OpenSH reads of the record. Classes without a schema are read without one by design and are
not reported.

| Rule | Level | Reports |
|------|-------|---------|
| `pack-length` | warning | A record whose declared length differs from its bytes (an aircraft gun block two bytes over its chunk, the small burning-oil generator's inner length). |
| `pack-class-header` | warning | A record whose class header differs from its controller's class; read with the controller's class. |
| `pack-unnamed` | warning | A controller without a class name (the flags' reflection controllers); read by the class its body names. |
| `pack-value-shape` | warning | A value of the wrong size or shape: a colour key of another size, an `Opacity` with a stray length, an `ObjectParticles` value with an extra wrapper (the pilot-ejection element). |
| `pack-extra-records` | warning | A controller with more data records than its class uses; the first is read. |
| `pack-unframed` | warning | A record without the property-tree framing; nothing of it is read. |
| `pack-stray-record` | warning | A container record of no known type (a byte out of step, a wrong length before it); skipped with the bytes it spans. |
| `pack-unreadable` | warning | A record or container file the readers refuse; nothing of it is loaded. |

### Overrides

Reported for each layer above the base (`--mod`, or a second `--data`), from the layers' own
provenance (`Vfs::overrides_of_layer`, `Vfs::provenance`).

| Rule | Level | Reports |
|------|-------|---------|
| `override-file` | info | A file a layer replaces, with the layer it hides. |
| `override-record` | info | For settings files (`.cfg .eqp .sns .ini .mis`): each section the layer replaces (with the keys that change), adds or drops. |

## The shipped sets

The three sets as shipped carry no error; `opensh-inspect` `it::real_check::real_check_shipped_sets_have_no_errors`
(*real data*) holds that and prints the counts per rule. The baseline:

| Rule | stock | OAE | GWX |
|------|------:|----:|----:|
| `ref-equipment-link` | 10 | 342 | 1 |
| `ref-key-command` | 7 | 7 | 5 |
| `ref-texture` | 0 | 37 | 28 |
| `ref-mission-class` | 0 | 0 | 69 |
| `ref-country` | 0 | 0 | 13 |
| `ref-equipment-table` | 0 | 2 | 3 |
| `ref-radar-boat-type` | 0 | 1 | 1 |
| `range-aircraft-speed` | 0 | 2 | 2 |
| `range-gun-angle` | 0 | 1 | 3 |
| `range-shell-speed` | 0 | 0 | 1 |
| `range-zone-hit-points` | 0 | 1 | 0 |
| `port-comment-first` | 27 | 65 | 106 |
| `port-padded-flag` | 6 | 6 | 9 |
| `port-repeated-section` | 2 | 1 | 1 |
| `port-long-name` | 0 | 30 | 59 |
| `pack-length` | 0 | 2 | 1 |
| `pack-value-shape` | 0 | 3 | 1 |
| `pack-unnamed` | 0 | 7 | 0 |
| `pack-class-header` | 0 | 1 | 0 |
| `pack-extra-records` | 0 | 0 | 1 |
| `pack-stray-record` | 0 | 7 | 0 |

A whole set checks in a few seconds; with a mod layer over a full set the override reports take
longer (every replaced settings file is compared record by record).

## Tests

- Unit tests, one or more per rule: `opensh-inspect` `check::tests` (`cargo test -p opensh-inspect --bins`).
- The synthetic data set: `check::tests::synthetic_data_reports_every_rule_in_its_file`
  writes a base layer and a mod layer to a temporary folder, one faulty file per rule, and checks that
  every rule is reported in its file and that valid names stay quiet.
- Real data: `it::real_check` (above), and `real_check_strict_turns_the_warnings_into_errors`.
