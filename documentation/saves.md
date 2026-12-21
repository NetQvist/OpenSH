# Saves

How OpenSH writes and reads save files:
structured, versioned JSON documents, never memory dumps. Save files of the stock data set's
format are only read by the career import (`campaign/career-import.md`).

## The framework (`opensh-save`)

A small crate at layer 1 (it needs `serde` and `serde_json` only), so the career save in
`opensh-campaign`, the patrol save and the replay use the same code. It knows nothing of
careers or patrols.

A save is one UTF-8 JSON object, pretty-printed (two spaces) with its keys sorted:

```
{
  "build": "OpenSH 0.1.0",
  "career": { ... },
  "format": 1,
  "kind": "career",
  "layers": [],
  "prints": ["<16 hex digits>"],
  "profile": "stock",
  "written": "<UTC time>"
}
```

- **Header** members: `format` (the kind's format version), `kind` (`career`, `patrol` or
  `replay`: `game/replays.md`), `profile` (the data profile id: `stock`, `oae`,
  `gwx`, `unknown`), `layers` (the folder names of the data layers above the base root,
  bottom to top; names only, never paths), `prints` (a fingerprint of each data root's own
  files: the base root first, then each layer bottom to top; 16 hex digits each; below),
  `build` (the build that wrote it) and `written` (UTC). `format`, `kind` and `profile` are
  required; `prints` is written when the game knows the data (a save without it loads as
  before); `build` and `written` are informational.
- **Layer fingerprints** (`replay::layer_fingerprints`, via `career::save_profile`): per
  root, 64-bit FNV-1a over the lower-case paths and sizes of the files it supplies, in path
  order, as the replay's whole-data fingerprint: a file added, removed or resized changes
  it, a same-size edit does not. Every save kind writes them; the patrol loader compares
  them ("Restoring"). Replays keep `replay.data`; the multiplayer hello is unchanged.
- **Body**: the kind's own members beside the header, read and written through `SaveDoc`
  (`put`, `read`, `read_into`). Unknown keys are ignored; a missing key takes its default;
  a value of the wrong type is an error naming its member and path
  (``save: `sim`: units[1]: missing field `body` ``).
- **Numbers**: floats round-trip bit for bit (`serde_json` with `float_roundtrip`; an `f32`
  is written in its own shortest form); `inf`, `-inf` and `NaN` are the strings `"inf"`,
  `"-inf"`, `"NaN"`. Map keys are strings (numbers as their text; a tuple or record key as
  compact JSON text). Hash maps are written in key order, so the same state gives the same
  text.
- **Damage**: a file cut off or not JSON fails the parse and is refused ("the save file is
  cut off", "not a save"). A patrol save also carries a check value (`check`) over its
  header and members, so one damaged or edited is refused (`game/saving.md`, "Loading
  before discarding"); the other kinds have none.
- **Writing** is atomic: the text goes to `<name>.tmp` in the same folder, is flushed to
  disk and renamed over the file. On an error the temporary file is removed and the old save
  stays as it was.
- **Old saves**: the INI-style text saves of earlier builds (a `[save]` header or a `;`
  comment first) are refused with "this <kind> save is in the old text format of an
  earlier build and cannot be loaded" (`SaveError::OldFormat`); there is no converter.

### Versions and upgrades

Each kind has a `Schema`: the oldest format still read, the current one and one upgrade
step per format change (`N → N+1`, a function rewriting the document's JSON). Loading:

1. parse; refuse text that is not a JSON object (old text saves: above);
2. read `format` and `kind`; a save of another kind is refused before any step runs;
3. a format newer than the build is refused ("newer than this build reads"), one older than
   the oldest supported is refused; otherwise run the steps in order up to the current
   format;
4. read the header; refuse a save of another profile or other layers (ids and layer names
   compared case-insensitively): "this save was made with the oae data; the game is running
   the stock data". The fingerprints are not compared here: `SaveProfile::changed_roots`
   names the roots whose fingerprint differs, and the patrol loader decides what follows.

Keep every step and a test fixture of each old format for as long as that format is
supported. A format change is: bump the schema's `current`, add the step, add the old
format's fixture, update this file. The chain's unit tests use a synthetic three-format
schema, so the machinery is tested while no real kind has a step.

### Development phase: base version

Until versioning starts, every kind stays at
**format 1**, the base version, with no upgrade steps and no old-format fixtures. Save
layouts may change freely meanwhile without bumping `format`; a field added since loads its
default, a field renamed is lost. Once versioning starts, each change bumps `format` and
adds a step `N → N+1` with a fixture.

### Saving a state type

State types derive their save (`opensh_save::serde` is serde, re-exported):

```rust
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
#[serde(default)]                // a missing key takes the type's default
pub struct Row {
    pub battery: f64,
    pending: Vec<PendingOrder>,
    #[serde(skip)]               // set again by the rebuild (class data)
    class: Arc<ClassParams>,
}
```

- **Every field is saved unless skipped.** Skip only what the rebuild or the data sets
  again (class parameters, shared tables, fitted sets), caches, per-frame scratch and held
  keys; anything that changes after spawning is saved (when unsure, save it). A value a
  step sets anew each tick is scratch only if nothing reads it earlier in the tick (the
  damage step's hits and repairs read which boat rooms stand dry before its flooding sets
  them, so `Row::dry` is saved). A type
  without `Default` names its blank value: `#[serde(default = "Shot::blank")]`.
- **Loading is in place.** `opensh_save::load_into(&mut value, &json)` (and
  `SaveDoc::read_into`) loads into the value the rebuild made (serde's
  `deserialize_in_place`): a struct's skipped fields keep the rebuilt value, a `Vec`'s
  items load into the existing ones (more saved items are added from the defaults, fewer
  cut the list); an `Option`, a map, a `Box` or an enum is replaced whole.
- **A thin mirror type** where a type cannot derive or must load into the rebuilt one
  field by field (a crew into the crew the scenario made, a gun mount into the fitted
  mount, the sky clock into the mission's): implement `opensh_save::Mirror` (`to_saved`,
  `load_saved`, `blank`) with a `Saved` struct, and `opensh_save::mirror_serde!(Type)`
  gives the type its `Serialize` / `Deserialize` through it. A `Saved` struct may hold
  `opensh_save::Value` members for tables loaded in place with `load_into`.
- Unit references are the save's unit numbers, which the restored state reuses; classes
  and data are referred to by their data names.

**To add a simulation subsystem** (weather, radar, ...):
1. derive `Serialize` / `Deserialize` on its state type (and the types inside), skipping
   what the rebuild sets; or write a mirror where it must check the rebuilt state;
2. add one line `"<name>" => <SimState field>,` to the `subsystems!` list in
   `opensh-sim/src/save/mod.rs` (member `sim.<name>`); a per-unit table also gets a line
   in `row_counts` (a save with another number of rows is refused), and each list in its
   rows whose length the data sets (one item per compartment, zone, mount, tube, slot)
   a line in `UNIT_LISTS` (below, "Restoring");
3. test: a unit test with `opensh_sim::save::round_trip(&state.x, &mut fresh.x)` (must be
   `Ok(None)`: equal after loading, and a second save is the same text), and the real-data
   group `real_save` (`opensh-sim/tests/it/real_save.rs`), whose `differences()` output
   names every field that did not come back.

## Career saves (`opensh_campaign::save`)

Format 1 (base version): the header and the `career` member, the `Career` as it derives
its save (keys in `campaign/careers/save-file.md`, "Career save file"; a career without a fit or
crew is completed on load); written atomically. The career lists of the menus are read the
same way, through the game's career desk (`opensh::campaign::listing`): a save that is
damaged, newer, in the old text format or of other data is not listed.

**The game** (`opensh::campaign::career`): `save_profile(vfs, id)` is the profile the game
runs (`SetRules::profile`, chosen when the data is opened) plus the layer names and fingerprints; `write_save` and `read_save` take it. A career started on one data set
and continued on another is refused with the message above.

## Patrol saves (mid-patrol)

Kind `patrol`, format 1. A patrol save holds the whole running game at one moment, so that
loading it resumes exactly that moment: the restored simulation runs on bit for bit as the
saved one would have (same random draws, same tick, same order of everything). It is built
from named fields, one member per subsystem, never from memory.

### What is in it

```
format, kind, ...   the header (kind "patrol")
patrol              what to rebuild: the scenario source, the seed, the title
sim                 tick, seed, origin (the mission frame, informational), and:
  classes             [{name, kind, model}]: the unit classes by their data names, in order
  units               [{name, kind, side, class, player, alive, spawned, removed,
                      released, loadout, cargo, cargo_ext, docked, fit_date, body}]:
                      every unit ever spawned; `released` true on a unit released
                      (removed for good, or spent in play: a torpedo run out, a wreck at rest)
  realism             the realism switches
  fidelity            the fidelity setting: profile, escort doctrine, switch overrides by name
                      (`simulation/fidelity.md`); missing: Faithful with no overrides
  tunables            the run's tunable overrides, key → value (`simulation/tuning.md`,
                      "Tunables"); written only when there are any, missing: none
  mission             the mission script (null: none)
  <name>              one member per simulation subsystem (physics, weapons, sensors, crew, ...)
  detail              the detail levels (`simulation/detail-levels.md`, "Detail levels"): each
                      unit's level and last check in play, who watches and the last check
                      with a reason to, the convoys run as a group, the switch
campaign, map, log, notepad, view, crew, marks, speech
                    one member per game-side part
check               the check value over the header and the other members (16 hex
                    digits; missing: a save from before it, loaded unchecked)
career              a career patrol: the career run, with the career itself under `career`
```

Inside a subsystem the members are the state type's fields as it derives them:
`physics.rows[3].helm.ordered_depth`, `weapons.rows[3].tubes`, `physics.pending[0]`.
Floats read back to the same bits (`f64` and `f32`, `inf`/`NaN` too). Unit references are the
save's unit numbers, which the restored state reuses (units are restored in spawn order,
removed and sunk ones included); classes are referred to by their data names.

### Restoring

The game rebuilds the scenario from its source (`patrol.source`: `mission` with the file and the boat
chosen on the single-missions page (`boat`: name, type and version, year; `null`: the
mission's own boat), `builtin`, `campaign` with the patrol start, or `career`, for the patrol of the saved career's orders with its outfit; with the save's seed),
then
`opensh_sim::save::restore` reads the save into it: classes that came later are loaded by
name (ships, boats and aircraft through the unit catalogue; torpedoes from the boats' loads
or the torpedo library), units that joined later are spawned and fitted again, and every
subsystem then loads its table in place over the rebuilt one (a per-unit table with
another number of rows than the rebuilt scenario is refused). Fields that only the data sets
(class parameters, shared tables) need not be saved: the rebuild sets them. A unit removed
for good or spent in play (`UnitInfo::released`, `simulation/performance.md`, "Long patrols") is saved with its
rows down to their inline values (no mounts, compartments, launchers, tracks; the lists
empty); the rebuild fills them again, the lists load empty, and the restore then frees
the rest as the saved state had (`SimState::release_rows`). A save whose units all lack `released`
(from before the release) loads whole and its removed units that no script can bring
back are released after loading. A save whose
classes or start units do not match the rebuilt scenario (a changed mission file or data)
is refused with `cannot restore the save: ...`.

**Lists the data sizes.** Before any table loads (every unit spawned and fitted), the
restore compares each unit's lists whose length the data sets with the rebuilt ones
(`opensh_sim::save::UNIT_LISTS`, `unit_list_mismatches`): compartments, bulkheads,
flotation zones and equipment items (`damage.rows[i]`), burn zones (`fire.rows[i]`), gun
mounts, aircraft parts, torpedo tubes and the bow, stern and deck storage slots
(`weapons.launchers[i]`). An in-place load would cut or grow such a list against the data
set beside it, so any difference refuses the save: ``the units' lists do not fit the
data: unit 12 `<name>`: 9 compartments in the save, 3 in the data
(`sim.damage.rows[12].flooded`)``, one entry per unit and kind of list, the first 8
listed (*ours*). Left out: units released in the save, saved lists left empty, lists that
change in play (holes, contacts, tracks, queues, stores left) and an escort's depth-charge
launchers (saved whole, they load as saved). Sensors and fittings hold no such list.

**A layer changed under its name** (*ours*). When the save's fingerprints differ from the
running data's while ids and layer names match, `saves::load` rebuilds it all the same
(`saves::read_with_changes` names the roots: `the base data`, ``layer `name` ``). Every
list fits: it loads, adapted, with a log warning naming the changed roots. Any list
differs: the refusal above, prefixed ``layer `name` changed since this save was made:``,
on the loader thread before the running game changes; every save stays on disk. A save
without fingerprints skips the comparison; the list check runs on every restore.

**Re-made at load.** Three states a loaded game starts afresh on purpose
(they are saved all the same, for a load in step, below). The sweeping beams of the watches, hydrophones and sonars start at
their first sector (AI), and the player boat's
crush-depth spread is drawn again from the save time. With the packs' type depths the player's
radar is switched off at the first tick (`simulation/sensors-radar.md`, Type depth and loads;
a load in step leaves it as saved). One step holds them, `SimState::apply_load_resets`: `opensh_sim::save::restore`
calls it last (the beams back to the start, the spread drawn again at the next tick). The
save, soak and replay determinism checks (`real_save_*`, `real_saves_*`,
`real_collision_save_round_trip_and_determinism`, `tools/soak.py`) apply it to the
reference run at the save moment too, so the run that goes on and the resumed one meet the
same resets and must then stay identical; any other field a load does not restore exactly
still shows as a difference (`save::differences`). A load that goes on in step with the
running game it was saved from, a multiplayer resync, re-makes none of them:
`opensh_sim::save::restore_in_step` (through `saves::rebuild_in_step`,
`net_game::battle::rebuild_resync`) keeps the saved beams, spread and radar, so the client equals the
host again.

How a subsystem saves its state and how to add one: "Saving a state type" above.

**What the simulation members hold** (the list in `subsystems!`; each type's
`#[serde(skip)]` fields are those it leaves to the rebuild):

| Member | Holds |
|---------|-------|
| `physics` | per unit: helm, rudder, throttle, battery, ballast and trim, compressed air, snorkel, wave motion (with the ticks to its next sample); the player's pending crew orders |
| `supplies` | per unit: fuel, CO2, oxygen and bottled oxygen, the diesel flags |
| `sea`, `seabed` | the sea model's keys and state (rebuilt if it changed); the floor samples and grounding |
| `avoid`, `ram`, `collisions` | collision avoidance, ramming runs, contacts in progress (between hulls, and of hulls with quays and piers: touching, exempt, tested last tick; the quays' walls are rebuilt from the data) |
| `weapons`, `tdc` | torpedoes in the tubes and in the reload racks, reloads part-way, torpedoes running, the TDC's inputs, lock and solution |
| `sensors`, `crew` | environment, sky clock and the light by place of its last update, every observer's visual, hydrophone and sonar tracks, each enemy sonar's last look at the player boats (the pings heard between its rounds), masts and snorkel masts (missing in older saves: stowed), radar, warning receiver, decoys and the enemy's radar intercepts, the enemy impairment's charge ring, out-of-charges count and blinding (`AcousticState::impairment`; missing in older saves: empty), each player boat's last hydrophone-block cause tick (missing in older saves: none); every man's fatigue, morale, health, post and the watch; whether fatigue is held (`crew.fatigue_held`; missing in older saves: not held) |
| `weather` | the weather now, the change under way, its timer and the forced changes still to come (the weather does not jump on reload) |
| `ai`, `convoy`, `air`, `fire`, `mission` | helmsmen's routes and alerts, convoys and their stations, aircraft and falling stores, the air bases and the date of the latest fit (a patrol adds them as groups stream in), fires and burning oil, the mission script's triggers, objectives and dormant groups |
| `damage`, `guns`, `asw` | hull and equipment damage, repairs part-way, flooding (with which boat compartments stand above the sea, read by the first tick's hits and repairs); guns, reloads and shells; escorts' hunts (with their plans and night sweeps), depth charges in the water, the units hostile to neutrals and until when |
| `land` | the land defence sites near the boat (batteries, flak, searchlights; their guns' next round, target, rounds and hits) and their shells in flight; a site out of play keeps only its inline values (no guns, empty name, class and model; a save that kept them whole is freed on load) |
| `searchlights` | every ship's and shore searchlight (observer, mount node) and the contact it lights since when |
| `hazards` | minefields and nets, the mines set off, the boats held in a net, survivors in the water and the ships that put them out (the measured models are rebuilt) |

An `Option` that is a whole subsystem (the weather, the mission script) is `null` when
there is none.

The game adds `map` (the maps' marks, rulers, circles, protractor and speed tools and
the plotted course) and `campaign` (a campaign patrol's streaming: the groups present
and their units, the next update; under `world` the living world: the air sessions'
probability and last session, the launches waiting for take-off and where the friendly
bases search after the player's contact report (`friendly_target`), the CAM ships already
launched (`cam_spent`; missing in older saves: none), the aircraft in play, the contact reports' slots, the orders
and their packs with the packs' reserve list (`orders.reserve`: the boats still waiting off
the map; a load takes it as saved, so a pack's boats never wait again; missing in older
saves: the list made when the world is rebuilt, less the boats a saved pack took), the
resupply state with the last U-tanker supply, the other boats'
attacks (`attacks`: their kills, the ships gone by group, each boat's last attack and count),
the port docked at, the pack boats brought into play, its message log and counts, the AI
boats' torpedoes running (`ai_torpedoes`: torpedo, boat, last position), the ships they
struck (`struck`: ship, boat), each AI boat's last shot (`last_shots`) and the AI shots
waiting for their tube's door (`waiting_shots`: boat, tube; the simulation saves the
waiting shot, so its torpedo is still followed after the load),
`campaign/living-world.md` "The living world"; missing in older saves: none). At the first
tick after a load a saved AI torpedo whose torpedo the restored simulation does not hold
(no such unit, not a torpedo, or released) is dropped with a log line, as is a struck pair
whose ship or boat it does not hold; a torpedo still running hits and credits its boat as
it would have without the load.

A **career patrol** adds `career` (the career run: the career file's name, never a
path, found again in the careers folder; the language of the headquarters messages; the
next check, the ships already counted, the units the player hit (`credit_hit`, `credit_weapon`), the men's health and the boat's damaged equipment (`damaged`, data slot names) at the last check, the world's
objectives, the grid request (`grid_change`) and the abandon order (`abandon`); under `tracker` the patrol tracker: phase, grid reached, time on station,
kills, the radio log, the radio messages still to come by table index, and the base the
flotilla moved to; under `career` the career itself as at the patrol's start, but for its
last U-tanker supply (`Career::last_tanker`, which follows the patrol's), as a career save
holds it). Loading
rebuilds the patrol from the career's orders and outfit, attaches a new run and reads the
saved state into it; when the patrol ends, the career file is written as usual. A career
patrol already back in base is not saved ("the patrol is over").

The window adds `log` (the message log's lines with their ticks, the radio
messages page, the captain's log; the log's other state, the reports last seen, starts as
at a mission start, and a career board's radio lines are not repeated), `notepad`
(under `notepad` the attack notepad's class, mast height, range, AOB and speed and a running
speed clock's first sighting (`clock`), and under `fire` the TDC panel's selection: tube,
running depth, speed setting), `view` (the station shown, set again on load, then
under `view` the camera: mode, orbit, look angles, zoom, each periscope's own aim in
`scope_aims` (attack, observation): train, elevation, power; gun and flak sight, free and
ship cameras (the ship camera's ridden ship, its held bearing and zoom step too; a save
without them rides the player's boat), focus; the model's eyes and the optic size are set
again), `crew` (the crew figures' reaction clocks: the running time, the last alarm, depth
charge, damage, torpedo and shock, the boat's torpedoes still running, the mounts' last
shots, the contact the bridge watch looks at; a frame's events and the harbour, set again
each frame, are not; the men's fatigue, morale and places are the simulation's and saved)
and `marks` (the hits on the hulls by unit number: `at` in the unit's model frame, `side`,
`damage`, `kind` (`shell`, `torpedo`, `from_above`); from which the damage marks follow,
`rendering/hull-marks.md`), and `speech` (the crew's spoken reports still waiting: the
game clock `game` and under `waiting`, in the order queued, each report's `speaker`,
`priority`, `timeout` in game seconds, `intercom`, voice-line `files` and the game time it
was `queued`; a report being said at the save is written as waiting, aged from the save,
and said again from its start after the load; `audio/crew-speech.md`, "Saved reports").
A part that does not read is logged and left as at a mission start. A save without `fire`
keeps the panel's selection, one without `crew` starts the crew calm, one without `marks`
has clean hulls, one without `speech` starts with no report waiting.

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
compares every table after loading and again after running on. The `real_save_faults`
groups of both crates (`opensh-sim/tests/it/real_save_faults.rs`,
`opensh/tests/it/real_save_faults.rs`) hold one test per load fault OpenSH guards against
(`game/fixes.md`, "Saves and robustness"): ships keeping their orders, pending AI orders,
an aircraft saved mid-stick, a ship out of the fight, a lapsed contact, a battery firing and
a lit searchlight, the player's credit for a ship sunk after the load, other boats'
torpedoes running with crew reports waiting (the state hash and the save text after ten
minutes), a contact prompt answered after its unit left, and the next patrol's orders after
a foreign port or a U-tanker.
`real_saves_after_a_layer_changed_under_its_name` loads a stock save after its scratch
layer (in the test's temporary folder) changed under its name: a ship's hull length is
refused with the report, a texture alone loads adapted; unit tests in `opensh-sim`
`save::tests`, `opensh-save` `tests` and `opensh` `saves::tests`. The window's parts have
unit round trips (`saves::tests` for the map, the view, the notepad and the panel's
selection, the waiting crew reports; `tdc_panel::tests` for the notepad with its clock;
`world::crew::cues::tests` for the crew's reaction clocks). The three track tables
(visual, hydrophone, sonar) hold only the tracks a pass touched (`sensors::table`), so
they are saved as they are.

**Game-side parts** (map marks, message log, notepad and TDC selection, view, crew
reaction clocks, waiting crew reports, campaign streaming, the career run) derive their
save, or have a saved mirror type, the same way and are written in the game's patrol save
(`opensh/src/saves.rs`, one member each; the window's parts through
`Game::save_parts` / `load_parts` in `window/lifecycle/parts.rs`, the waiting crew reports
through the game's sound, `GameAudio::speech_snapshot` / `restore_speech`; the simulation
thread's in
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

Saving is never refused: at any moment of a mission or patrol the player can save, in the
middle of an engagement or in a mission's opening too. Only a game with no boat to save, or a patrol that is over, has nothing to save
(`saves::capture`). A crash, a freeze and a lost graphics device save the running patrol to
`emergency.patrol` before the program ends (`game/diagnostics.md`, "Emergency save").
The in-game menu's Save, the quick-save key and the autosave points save
(`game/saving.md`, "Autosaves", "Quick save and quick load"); an autosave is never written in
a replay played back, a multiplayer battle, a game with no source or no saves folder, or
with the boat lost. Loading is always allowed, except an ironman career's save that is no
longer its newest (`game/saving.md`, "Ironman careers").

### Where a save goes

`saves::SaveTarget::place` (`saves/slots.rs`): a named save to `<name>.patrol`, the quick
save to `quicksave.patrol`, an autosave to the next `Autosave <n>.patrol` of its career
(`career=<file>`) or run (`saves::owner_key`, the key `SaveOwner::of` gives the save body
before it is written): the lowest free number while the career or run has fewer than
`[Saves] AutosaveSlots`, else its oldest by the header's `written` (a save without it
counts as the oldest; then the lowest number). Every save of an ironman career (the
`career.career.ironman` flag) goes to `Ironman <career file stem>.patrol`.
`saves::run_of` also reads a save's career file and ironman flag; an ironman save is stale
when the career file of the same name in the `careers` folder beside the saves folder holds
more patrols than the saved career or has ended since.

### Size and speed

The busiest single mission of each set with every group joined, 300 s run, saved and
restored by `real_save_busy_convoy_size_and_time` (`opensh-sim/tests/it/real_save.rs`,
realtest profile, one set alone):

| Set | Units | Save | Write | Parse | Parse and restore |
|-----|-------|------|-------|-------|-------------------|
| stock | 82 | 3.7 MB | 29 ms | 9 ms | 38 ms |
| OAE | 82 | 3.0 MB | 19 ms | 7 ms | 28 ms |
| GWX | 80 | 1.5 MB | 9 ms | 4 ms | 6 ms |

The pretty-printed JSON is about half again the size of the earlier INI text, which
parsed in 0.3–2 s for the same missions; the JSON parses in milliseconds.
