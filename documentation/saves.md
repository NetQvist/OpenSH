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
Written=<UTC time>

[career]
...

[end]
Checksum=0123456789abcdef
```

- **Header** `[save]`: `Format` (the kind's format version), `Kind` (`career`, `patrol` or `replay`: `game/replays.md`),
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

Until versioning starts (ADR 0021, "Development phase"), every kind stays at
**Format 1**, the base version, with no upgrade steps and no old-format fixtures. Save
layouts may change freely meanwhile without bumping `Format`; saves from older development
builds may then fail to load (a missing field is named) and are not migrated. Once
versioning starts, each change bumps `Format` and adds a step `N → N+1` with a fixture.

## Career saves (`opensh_campaign::save`)

Format 1 (base version): the header, then `[career]`, `[orders]`, `[patrol <n>]` and the
between-patrols sections `[fit]`, `[barracks]`, `[man <id>]`, `[recruit <id>]`, `[awards]`
and `[log]` (keys in `campaign/careers.md`, "Career save file"; all optional, a file without them
is completed on load), then the end marker; written atomically. The career
lists of the menus are read the same way, through the game's career desk
(`opensh::campaign::listing`): a save that is damaged, newer or of other data is not
listed.

Career files of older development builds (no `[save]` header, `Format` inside `[career]`,
no end marker) are not upgraded: they are refused with "this career save is from an older
development build and cannot be loaded". They were development files only.

**The game** (`opensh::campaign::career`): `save_profile(vfs, id)` is the profile the game
runs (`SetRules::profile`, chosen when the data is opened) plus the layer names; `write_save` and `read_save` take it. A career started on one data set
and continued on another is refused with the message above.

## Patrol saves (mid-patrol and quick saves)

Kind `patrol`, format 1. A patrol save holds the whole running game at one moment, so that
loading it resumes exactly that moment: the restored simulation runs on bit for bit as the
saved one would have (same random draws, same tick, same order of everything). It is built
from named fields, one section per subsystem, never from memory (ADR 0021 point 5).

### What is in it

```
[save]            header (Kind=patrol)
[patrol]          what to rebuild: the scenario source, the seed, the title, the time
[sim]             Tick, Seed, Classes, Units (and the mission frame origin, informational)
[sim classes]     <i>.name / .kind / .model: the unit classes by their data names, in order
[sim units]       <i>.name / .kind / .side / .class / .player / .alive / .spawned /
                  .removed / .loadout / .cargo / .cargo_ext / .body.*: every unit ever
                  spawned; `.released=1` only on a unit released (removed for good,
                  or spent in play: a torpedo run out, a wreck at rest)
[sim realism]     the realism switches
[sim <name>]      one section per simulation subsystem (physics, weapons, sensors, crew, ...)
[sim detail]      the detail levels (`simulation/detail-levels.md`, "Detail levels"): each unit's
                  level and last check in play, who watches and the last check with a
                  reason to, the convoys run as a group, the switch; optional (a save
                  without it starts at full detail; one without the watching table with
                  every unit watching)
[game <name>]     one section per game-side part (map, log, notepad, view, campaign
                  streaming, career run)
[career <name>]   a career patrol: the career save's own sections, renamed
[end]             checksum
```

Inside a subsystem section the keys are field paths: `rows.3.helm.ordered_depth=12.5`,
`rows.3.tubes.n=5`, `pending.0.command=Depth`. Numbers use the shortest text that reads back
to the same bits (`f64` included, `inf`/`NaN` too). Unit references are the save's unit
numbers, which the restored state reuses (units are restored in spawn order, removed and
sunk ones included); classes are referred to by their data names.

### Restoring

The game rebuilds the scenario from its source (`[patrol] Source`: the mission file with
the boat chosen on the single-missions page (`Boat`, `BoatType`, `BoatVersion`, `BoatYear`;
absent: the mission's own boat), the built-in scenario, the campaign patrol start, or `career`: the patrol of the saved
career's orders with its outfit; with the save's seed), then
`opensh_sim::save::restore` reads the save into it: classes that came later are loaded by
name (ships, boats and aircraft through the unit catalogue; torpedoes from the boats' loads
or the torpedo library), units that joined later are spawned and fitted again, and every
subsystem then overwrites its table with the saved values. Fields that only the data sets
(class parameters, shared tables) need not be saved: the rebuild sets them. A unit removed
for good or spent in play (`UnitInfo::released`, `simulation/performance.md`, "Long patrols") is saved with its
rows down to their inline values (no mounts, compartments, launchers, tracks; the lists
`n=0`); the rebuild fills them again, the lists load empty, and the restore then frees
the rest as the saved state had (`SimState::release_rows`). A save without the `released`
lines (from before the release) loads whole and its removed units that no script can bring
back are released after loading. A save whose
classes or start units do not match the rebuilt scenario (a changed mission file or data)
is refused with `cannot restore the save: ...`.

### Saving a subsystem's state (the hook for every system)

Each subsystem saves itself through `opensh_save::Persist` (`opensh-save/src/persist.rs`):

```rust
pub trait Persist {
    const LEAF: bool = false;            // one `key=value` line (numbers, names, enums)
    fn save(&self, s: &mut DocSection, key: &str);
    fn load(&mut self, s: &DocSection, key: &str) -> Result<(), SaveError>;
}
```

It is implemented for numbers, `bool`, `String`, `Arc<str>` (written like a `String`),
`Option`, `Box`, `Vec`, `VecDeque`, arrays, tuples, `BTreeMap`/`HashMap` (written in key
order) and the glam vectors. A struct lists its
saved fields once, and every field it does not save in a `[skip: ...]` list:

```rust
opensh_save::persist_struct!(Row { battery, air, pending, helm as "Helm" } [skip: class, cache]);
opensh_save::persist_enum!(Mode { Patrol, Attack });   // unit-only enums, by name
opensh_save::persist_variants!(Program {                // enums with data
    Straight as "straight",
    Ladder { straight_run, leg } as "ladder",
});
opensh_save::persist_newtype!(UnitId);
```

**Every field is classified.** `persist_struct!` destructures the struct exhaustively
(no `..`), so a field added to a saved struct does not compile until it is listed as saved
or skipped. Skip only what the rebuild or the data sets again (class parameters, shared
tables, fitted sets), caches, per-frame scratch and held keys; anything that changes after
spawning is saved (when unsure, save it). Group the skip list with a comment saying why.
The macro must be invoked where every field is visible (a child module of the type's).
`persist_variants!` names every field of each variant, so it is exhaustive too.

`persist_variants!` writes the variant's name under `key` and its fields under
`key.<field>`. `load` reads *into* the existing value: unsaved fields keep what the rebuild
gave them, lists grow with `Default` items or are cut to the saved length. A saved list
length larger than its section's key count (each item writes at least one key) is refused
as a bad value, so an edited save cannot ask for a huge allocation (`persist::list_len`). A field of
`persist_struct!` may carry a mode in brackets; the text stays that of the plain type:

| Mode | For |
|------|-----|
| `target [option UnitId(0)]` | an `Option` of a type without a `Default` (a saved `Some` loads into the value given) |
| `seen [vec UnitId(0)]` | a `Vec` of a type without a `Default` (grown with the value given) |
| `tubes [rows]` | rows the rebuilt state already has; the saved count must match |
| `securing [if_saved]`, `homing [if_saved "n"]` | a field older saves lack: loaded only when `key.<field>` (or `key.<field>.n`) is there |

Write `Persist` by hand only for a format of its own or a check against the rebuilt state
(the helpers `persist::{save_slice, load_slice, save_option, load_option_with,
load_vec_with}`).

**To add a simulation subsystem** (weather, radar, ...):
1. create `<module>/save.rs` as a child module (`mod save;` in the module file, so it sees
   private fields) and implement `Persist` for the state type, listing every field that
   changes after spawning (timers, counters, cooldowns, orders, contacts, stores, partial
   progress) and skipping the rest by name (`[skip: ...]`); when unsure, save it;
2. add one line `"<name>" => <SimState field>,` to the `subsystems!` list in
   `opensh-sim/src/save/mod.rs` (section `[sim <name>]`);
3. test: a unit test with `opensh_sim::save::round_trip(&state.x, &mut fresh.x)` (must be
   `Ok(None)`), and the real-data group `real_save` (`opensh-sim/tests/it/real_save.rs`), whose
   `differences()` output names every field that did not come back.

**What the simulation sections hold** (the list in `subsystems!`; each `save.rs` says which
fields it leaves to the rebuild):

| Section | Holds |
|---------|-------|
| `physics` | per unit: helm, rudder, throttle, battery, ballast and trim, compressed air, snorkel, wave motion (with the ticks to its next sample); the player's pending crew orders |
| `supplies` | per unit: fuel, CO2, oxygen and bottled oxygen, the diesel flags |
| `sea`, `seabed` | the sea model's keys and state (rebuilt if it changed); the floor samples and grounding |
| `avoid`, `ram`, `collisions` | collision avoidance, ramming runs, contacts in progress |
| `weapons`, `tdc` | torpedoes in the tubes and in the reload racks, reloads part-way, torpedoes running, the TDC's inputs, lock and solution |
| `sensors`, `crew` | environment, sky clock and the light by place of its last update, every observer's visual, hydrophone and sonar tracks, masts, radar, warning receiver, decoys and the enemy's radar intercepts; every man's fatigue, morale, health, post and the watch; whether fatigue is held (`crew.fatigue_held`; missing in older saves: not held) |
| `weather` | the weather now, the change under way, its timer and the forced changes still to come (the weather does not jump on reload) |
| `ai`, `convoy`, `air`, `fire`, `mission` | helmsmen's routes and alerts, convoys and their stations, aircraft and falling stores, the air bases and the date of the latest fit (a patrol adds them as groups stream in), fires and burning oil, the mission script's triggers, objectives and dormant groups |
| `damage`, `guns`, `asw` | hull and equipment damage, repairs part-way, flooding; guns, reloads and shells; escorts' hunts, depth charges in the water |
| `land` | the land defence sites near the boat (batteries, flak, searchlights; their guns' next round, target, rounds and hits) and their shells in flight; a site out of play keeps only its inline values (no guns, empty name, class and model; a save that kept them whole is freed on load) |
| `searchlights` | every ship's and shore searchlight (observer, mount node) and the contact it lights since when |
| `hazards` | minefields and nets, the mines set off, the boats held in a net, survivors in the water and the ships that put them out (the measured models are rebuilt) |

An `Option` that is a whole section (the weather, the mission script) writes `present=1`
or `present=` (none).

The game adds `[game map]` (the maps' marks, rulers, circles, protractor and speed tools and
the plotted course) and `[game campaign]` (a campaign patrol's streaming: the groups present
and their units, the next update; under `world.*` the living world: the air sessions'
probability and last session, the launches waiting for take-off and where the friendly
bases search after the player's contact report (`friendly_target`), the aircraft in play, the contact reports' slots, the orders
and their packs, the resupply state with the last U-tanker supply, the other boats'
attacks (`attacks`: their kills, the ships gone by group, each boat's last attack and count),
the port docked at, the pack boats brought into play, its message log and counts,
`campaign/living-world.md` "The living world"). The AI torpedoes in the water and the ships
they struck are not saved.

A **career patrol** adds `[game career]` (the career run: the career file's name, never a
path, found again in the careers folder; the language of the headquarters messages; the
next check, the ships already counted, the units the player hit (`credit_hit`, `credit_weapon`; missing in older saves: none), the men's health at the last check, the world's
objectives, the grid request (`grid_change`) and the abandon order (`abandon`); under `tracker.*` the patrol tracker: phase, grid reached, time on station,
kills, the radio log, the radio messages still to come by table index, and the base the
flotilla moved to) and the career itself as at the patrol's start, its career save
sections renamed `[career career]`, `[career orders]`, `[career patrol <n>]`, ... Loading
rebuilds the patrol from the career's orders and outfit, attaches a new run and reads the
saved state into it; when the patrol ends, the career file is written as usual. A career
patrol already back in base is not saved ("the patrol is over").

The window adds `[game log]` (the message log's lines with their ticks, the radio
messages page, the captain's log; the log's other state, the reports last seen, starts as
at a mission start, and a career board's radio lines are not repeated), `[game notepad]`
(the attack notepad's class, mast height, range, AOB and speed, a running speed clock's
first sighting under `notepad.clock`, and the TDC panel's selection under `fire`: tube,
running depth, speed setting), `[game view]` (the station shown, set again on load, then
the camera: mode, orbit, look angles, zoom, each periscope's own aim under
`view.scope_aims.0` (attack) and `.1` (observation): train, elevation, power; a save
without them gives both scopes the saved look; gun and flak sight, free and ship cameras
(the ship camera's ridden ship, its held bearing and zoom step too; a save without them
rides the player's boat), focus; the model's eyes and the optic size are set again) and `[game crew]` (the crew
figures' reaction clocks, `cues.*`: the running time, the last alarm, depth charge,
damage, torpedo and shock, the boat's torpedoes still running, the mounts' last shots,
the contact the bridge watch looks at; a frame's events and the harbour, set again each
frame, are not; the men's fatigue, morale and places are the simulation's and saved) and
`[game marks]` (the hits on the hulls, `unit.<id>=x y z side damage kind;…` in the unit's model
frame, kind 0 shell, 1 torpedo, 2 from above, an older save's five numbers read as a shell; the
fires' soot stains, `stain.<id>=zone x y z size dose;…`; from which the damage marks follow, `rendering/hull-marks.md`). A
part that does not read is logged and left as at a mission start. Older saves load: one
without `notepad.clock` has the clock stopped, one without `fire` keeps the panel's
selection, one without `[game crew]` starts the crew calm, one without `[game marks]` has clean hulls.

Groups that joined a campaign patrol later are fitted again with the patrol's start
date.

**Starting a loaded game.** The game readies a loaded state as it readies a new one
(`window/lifecycle.rs` `Game::new`), except what the save holds: a restored state
(`sky::is_restored`, its clock has run) keeps its weather, sea and the sensors' visibility
(`sky::start_weather` does nothing), and giving the sea floor its source again keeps the
saved floor samples and contacts (`SeabedState::set_source` resets the rows only when it
replaces a source). Ships that joined later are fitted again with the patrol's start date
(the date each was fitted is not saved), so an escort's depth-charge launchers load as saved
over the rebuilt set. The soak (`game/tests.md`, "Soak") checks this path: it readies the
loaded state as the window does and compares it with the saved run after 10 minutes.

**Tests.** `opensh-sim` `save::tests` (a synthetic scenario with changing weather saved
mid-run, restored, run on: identical) and every subsystem's own round trip;
`opensh-sim/tests/it/real_save.rs` over the three sets (the escort scenario saved at 360 s with
the boat at 55-70 m and the escort hunting it; the first single mission with every group
joined), and `opensh/tests/it/real_saves.rs` through the game's own files (a campaign
patrol with its traffic, 20 min then 10 min; a single mission; the XXI mission with a
VIIC/41 of 1943 chosen; the danger rule). Each
compares every table after loading and again after running on. The window's parts have
unit round trips (`saves::tests` for the map; `tdc_panel::tests` for the notepad with its
clock and the panel's selection, and an older notepad without them;
`world::crew::cues::tests` for the crew's reaction clocks). Saves measure 40 KB to
2 MB (a campaign patrol with about 50 ships; a mod pack's first career patrol with about
120 units 1.7–2.1 MB), written in tens of milliseconds (`game/load-benchmark/README.md`). The
three track tables (visual, hydrophone, sonar: one track per observer and target) write
only the tracks that differ from a fresh one, bit for bit (`sensors::table`); the rest
load as fresh tracks, and saves with the full tables load the same. Written in full they
were 330,000 lines, 10 MB of an 11 MB career save, and the INI reader's repeated-key
check scanned the section per key: 97 s to read it (now a key set once a section has 32
keys, `opensh_formats::ini`).

**Game-side parts** (map marks, message log, notepad and TDC selection, view, crew
reaction clocks, campaign streaming, the career run) implement `Persist` the same way and are written in the game's patrol save
(`opensh/src/saves.rs`, sections `[game <name>]`; the window's parts through
`Game::save_parts` / `load_parts` in `window/lifecycle.rs`, the simulation thread's in
`saves::capture`).

**One tick for both halves.** The window asks the simulation thread for its part
(`SimControl::Capture`). The thread first carries out the orders and career requests it
holds (one tick, so none is lost to the save), publishes everything up to that tick, captures
and answers with the tick (`sim_thread::Captured`), then runs no tick until the window lets
it go. The window takes the mailbox (which then ends at the captured tick), lets the
thread go and adds its parts (hull marks, map, log) from the same tick
(`window/shell/saves.rs`); it waits at most 5 s for the answer, which comes between two
batches.

### When saving is allowed

The original lets the player save only on patrol and away from danger, never in the middle
of an engagement or during a mission's opening. OpenSH's definition
of danger (`opensh_sim::save::save_block`; the thresholds are *guesses*):

- the first `OPENING_SECONDS` (120 s) of a scenario;
- no boat, or the boat lost;
- an enemy escort within `DANGER_RANGE` (15 km) investigating, searching or attacking;
- an enemy ship within 15 km alerted (it has seen the boat, a torpedo or gunfire);
- an enemy aircraft within 15 km;
- any torpedo running.

The in-game Save and the quick-save key follow the same rule (the quick keys are OpenSH's
addition; the original has none); a refused save says why in the message log. Loading is
always allowed.

