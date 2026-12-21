# Campaign: importing a career in the stock format

A career saved in the stock data set's format can be carried into OpenSH: its career folder
(the game's own text files) is read into a new OpenSH career
save (`careers/save-file.md`, "Career save file") in the careers folder next to the settings file.

## Where

- **Menu:** SAVED CAREER's Import button (`ui/screens/career.md`, career pages) asks about each
  career folder found, one at a time (Import / Next / Cancel); the imported career is
  selected in the list and a message names what was not carried over. With none found it
  says to name the folder in `OPENSH_IMPORT_CAREERS`.
- **Command line:** `opensh --data <set> --import-career <folder>` imports one folder,
  prints the save's path and the report, and exits (`game/running.md`).
- **Found** (`opensh::campaign::import::search_roots`, `opensh_campaign::import::find_careers`):
  under the folders of `OPENSH_IMPORT_CAREERS` (a path list) and the documents folder
  (`USERPROFILE`/`HOME` + `Documents`): each root itself, its sub-folders, `<root>/Careers/*`,
  `<root>/data/cfg/Careers/*` and `<root>/*/data/cfg/Careers/*` (the game's user-data
  folders, one per data set), every folder holding a `Careers_<n>.cfg`.

Both use the career desk (`CareerDesk::original_careers`, `import_career`) or
`campaign::import::import_into`: the running data set's `CareerData`, the settings'
realism, a seed from the captain's name and the folder (the same folder gives the same
career). The save is written with the running data profile.

## What is carried over (`opensh_campaign::import::import`)

| OpenSH | From |
|--------|------|
| Captain | `PlayerName` (else the folder's name) |
| Flotilla | `CrtFlotilla`, else the last patrol's `Flotilla` (a name string), else the history's last `Flotilla<k>` (an index); a string matches a flotilla's, else an index |
| Boat, version name, boat name | `SubType`/`SubVersion` (else the last patrol's), `SubName` of the last patrol |
| Renown | `Renown` |
| Next patrol | an unfinished last patrol (`End…` 0) sails again: its departure and `PatrolArea` are the orders, same number; else the career's `Crt…` day, else the last return plus `[TIME] NbDaysInBase`, at a seeded hour (`departure_minute`); base and grid otherwise as a new career's (`CareerData::orders`) |
| Patrols done | each finished `[PATROL n]`: dates, grid, base (`EndLocation` string), boat, orders carried out, hull (`HullIntegrity` %), renown (`DeltaRenown`), ships sunk by count and tonnage |
| Renown earned, rank | the finished patrols' `DeltaRenown` summed; the rank by `RankLevel` as always |
| Fit | `Z01`, `M01`..`S03`, `<slot>Upg` (negative = none); none at all: the year's standard fit |
| Torpedo load | the tube and internal places (`ForeTube<i>`, `AftTubes<i>`, `ForeResIntern<i>`, `AftResIntern<i>`), as the data's default loads; none: the year's default load |
| Supply | the flotilla's dated entry on the date |
| Decorations | `Medal<k>` ≥ 0 as a `MedalScore` index (*ours*), dated on the import's date |
| Since in flotilla | the history's last `StartYear/Month/DayInFlotilla<k>` |
| War over | `WarOver=true` ends the career |
| Crew | `Crew_Career_<nn>.cfg` read as a roster (`parse_roster`) and placed as a new career's crew (`Barracks::from_entries`: men aboard up to the complement, start compartments); `HeadIdx`, `MedalsInx<k>` (place k holds the number k, menu-string order; a number in another place is ignored), each medal with what an award gives (`Crewman::add_medal_bonuses`: `HpStep` or `HpStep1stClass` hit points, the badge's morale floor, the wound badge's fatigue ceiling; `campaign/careers/barracks.md`), `WasWounded`; no crew file: the flotilla's starting crew |
| Log | started; each finished patrol |

Ships sunk: the files keep only counts and tonnage, so each finished patrol gets one entry per
ship (merchants, warships, the rest), unnamed, the kind's tonnage shared equally (*ours*):
the career totals, the patrol lines and the aces' standings agree with the imported files.

## Report (`ImportReport`)

Lines `not carried over: …` name what the career cannot hold: the unfinished patrol (sailed
again), `PlayerRank` and `Experience`, external and extra torpedo places, non-zero planes
downed, crew lost and wounded, medals and promotions of a patrol, systems' damage (repaired
in base), `Finished=true`, pending crew promotions/medals/qualifications, men of the crew
file not aboard, and the patrol saves of the stock format (sub-folders; not imported). Lines
`unverified: …` name readings of ours (`DeltaRenown`, decoration and medal indices;
`open-values.md`, "Career between patrols").

## Errors

`ImportError`: no career file (`NotACareer`), unreadable files (`Io`), a flotilla or boat
the data lacks (`NoFlotilla`, `NoBoat`), no orders on the date (`NoOrders`). The menu shows
the reason; the command line exits with it.

## Tests

- Unit (`opensh_campaign::import`, synthetic files of ours): an open patrol sailed again,
  a finished one with its ships, fit, load, decorations and the report's lines; the crew
  file's men, medals and wounds; a career in base leaving on its date; refusals; folders
  found in the user-data layout.
- Real (`real_career_import`, `#[ignore]`): every career in the stock format found under
  `OPENSH_IMPORT_CAREERS` or the documents imports on the stock data and reads back.
