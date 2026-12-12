# Saves

How OpenSH writes and reads save files, per ADR 0021 (`decisions/0021-structured-versioned-saves.md`):
structured, versioned text documents, never memory dumps. The original game's save files are
not a model and are never opened.

## The framework (`opensh-save`)

A small crate at layer 1 (it needs only the shared INI reader of `opensh-formats`), so the
career save in `opensh-campaign` and any later mission or patrol save, wherever it lives, use
the same code. It knows nothing of careers or patrols.

A save is a UTF-8 text file in the shared INI dialect (whole-line `;` comments):

```
; OpenSH career save
[save]
Format=1
Kind=career
Profile=stock
Layers=
Build=OpenSH 0.1.0
Written=2026-12-12T10:30:00Z

[career]
...

[end]
Checksum=0123456789abcdef
```

- **Header** `[save]`: `Format` (the kind's format version), `Kind` (`career` or `patrol`),
  `Profile` (the data profile id of ADR 0019: `stock`, `oae`, `gwx`, `unknown`), `Layers`
  (the folder names of the data layers above the base root, bottom to top, `|`-separated;
  names only, never paths), `Build` (the build that wrote it) and `Written` (UTC). `Format`,
  `Kind` and `Profile` are required; `Build` and `Written` are informational.
- **Body**: the kind's own sections, written and read through `SaveDoc` / `DocSection`.
  A required field that is missing or empty is an error naming the section and key
  (``save: missing `Crew` in [career]``); a value that does not parse names the value too.
  Unknown keys are ignored.
- **End marker** `[end]` with `Checksum`: 64-bit FNV-1a, as 16 hex digits, over every byte
  before the `[end]` line with carriage returns left out (a line-ending conversion keeps it
  valid). No `[end]` line, or no `Checksum` line after it: the file was cut off and is
  refused. A wrong checksum: the file is damaged and is refused. Someone editing a save by
  hand writes `Checksum=none`; only the marker is then checked and a warning is logged.
  A checksum rather than only a marker because a marker cannot catch damage in the middle.
- **Writing** is atomic: the text goes to `<name>.tmp` in the same folder, is flushed to
  disk and renamed over the file. On an error the temporary file is removed and the old save
  stays as it was.

### Versions and upgrades

Each kind has a `Schema`: the oldest format still read, the current one, one upgrade step
per format change (`N → N+1`, a function rewriting the document) and, for formats from
before the header, where they kept their version (`legacy_format`). Loading:

1. parse; if there is a header, check the end marker, then the `Kind` (a save of another
   kind is refused before any step runs);
2. read the format (header, else the legacy key). A headerless file without a legacy key
   that has a section named after the kind (`[career]`) is refused as "from an older
   development build"; anything else without a format is "not a save";
3. a format newer than the build is refused ("newer than this build reads"), one older than
   the oldest supported is refused; otherwise run the steps in order up to the current
   format;
4. read the header; refuse a save of another profile or other layers (ids and layer names
   compared case-insensitively): "this save was made with the oae data; the game is running
   the stock data".

Keep every step and a test fixture of each old format for as long as that format is
supported. A format change is: bump the schema's `current`, add the step, add the old
format's fixture, update this file. The chain's unit tests use a synthetic three-format
schema, so the machinery is tested while no real kind has a step.

### Development phase: base version

Until the owner says versioning starts (ADR 0021, "Development phase"), every kind stays at
**Format 1**, the base version, with no upgrade steps and no old-format fixtures. Save
layouts may change freely meanwhile without bumping `Format`; saves from older development
builds may then fail to load (a missing field is named) and are not migrated. Once
versioning starts, each change bumps `Format` and adds a step `N → N+1` with a fixture.

## Career saves (`opensh_campaign::save`)

Format 1 (base version): the header, then `[career]`, `[orders]` and `[patrol <n>]` (keys
in `campaign.md`, "Career save file"), then the end marker; written atomically. The career
list of the menus reads `[career]`, `[orders]` and `[patrol <n>]` directly and ignores the
header.

Career files of older development builds (no `[save]` header, `Format` inside `[career]`,
no end marker) are not upgraded: they are refused with "this career save is from an older
development build and cannot be loaded". They were development files only.

**The game** (`opensh::campaign::career`): `save_profile(vfs)` is the profile the game runs
(`set_running_profile`, called when the data is opened; else `OPENSH_PROFILE` or detection)
plus the layer names; `write_save` and `read_save` take it. A career started on one data set
and continued on another is refused with the message above.

## Patrol saves (`opensh_campaign::save::patrol`) — skeleton

Not written or loaded by the game yet. The types follow ADR 0021 point 5: `PatrolSave`
(campaign time, `RngSave` seed and tick, the mission frame's origin, the units) and
`UnitSave` (data class name, own name, kind, side, player, alive, position in map metres,
heading in degrees, speed in m/s, `OrdersSave`, `DamageSave`, `CrewMemberSave`s,
`StoresSave`). Kind `patrol`, format 1; sections `[patrol]` and `[unit <i>]` (keys in the
module docs). Done:

- the types, their document form (both ways) and round-trip tests;
- `PatrolSave::capture(&SimState, time)`: units (removed ones left out), positions
  (origin + mission-frame body), heading, speed, the helm's ordered speed, course and depth,
  hull integrity, compartment flooding, boat-system health (fixed save names per system),
  the battery; the seed and the tick (the simulation derives its random streams from the
  seed and the tick, so the tick is the random position).

Remaining before a patrol can be saved and resumed:

- restoring a `SimState` from a `PatrolSave` (classes resolved by name through the unit
  catalogue, spawn order, the systems' rows set from the saved values) and a test that a
  restored run continues identically to the original;
- the telegraph, rudder, pending crew orders and AI state (waypoints, convoy stations,
  escort doctrine, attack state); torpedoes in flight with their settings;
- the crew roster (names, stations, health, fatigue, qualifications) — `crew` is empty;
- stores: torpedoes aboard and in the tubes by type name, gun rounds, fuel — only the
  battery is captured;
- the rest of the damage state (breaches and leaks, equipment items, fires, keel);
- sensors and contacts, the map's drawings and marks, the message log, the campaign
  streamer's state and the career's patrol tracker;
- the game's save and load commands and where patrol saves live.
