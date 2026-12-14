# 0019 — Data layers and profiles

**Status:** Accepted (2026-12-12). Extends 0003 (data roots and mods).

**Context:** OpenSH runs three data sets: stock and the OAE and GWX mod packs. The packs
change a lot: values, file layouts, interface layouts (a 1920x1080 canvas, extra panels,
renamed groups and pages), missing or extra records. Each set is a full copy chosen with
`--data`, and code copes with the differences where it meets them. Users will also install
smaller mods over a set, the way mod packs are installed over stock. We need one way to
stack data, one way to know which set is running, and one rule for where a per-set
difference is handled.

**Decision:**
1. **Layers.** A data set is a base root plus mod layers on top, bottom to top; later layers
   win per file, paths case-insensitive (`opensh-vfs`). A layer is laid out like a root
   (`<layer>/data/...`) and holds only the files it adds or replaces. Flags: `--data <root>`
   (repeatable; several roots are layered in order), `--mod <layer>` (repeatable). Environment:
   `OPENSH_DATA` and `OPENSH_MODS` (a path list, `;` on Windows, `:` elsewhere); the
   environment's mods apply only when neither `--data` nor `--mod` is given. The full copies
   (`assets/oae`, `assets/gwx`) stay single-layer sets. `Vfs::provenance(path)` says which layer
   a file comes from and which lower layers it hides; opening logs what each layer supplies
   and replaces. Layers are read-only like everything else: nothing is ever written to a
   data root or a layer.
2. **Profiles.** `opensh_app::profile::detect(&vfs)` tells the set from characteristic values
   of the merged view (a pack installed as a layer over stock is that pack):
   - deciding signal: the menu layout's `[Settings] SlidingSpeed` — stock 200, OAE 999999,
     GWX 12000 (`notes/formats/menu-ini/README.md`);
   - confirming signal: `data/Cfg/Main.cfg`, shipped by the packs only
     (`notes/content/rules/career.md`); agreement gives `Confidence::Confirmed`, otherwise
     `Likely`;
   - version guess: the first dotted number of menu string 13 (the main menu's motto line),
     where the OAE pack names its version (`1.5`); stock and GWX name none.
   Anything else is `ProfileId::Unknown`. `OPENSH_PROFILE` (or a flag the executable adds)
   forces a profile (`profile::choose`). The result is `Profile { id, name, version,
   confidence, evidence }`.
3. **Order of truth for a per-set difference** — use the first that works:
   1. *The data.* Read the value, key, file or item that carries the difference. Most
      differences are already like this (a pack's `Zones.cfg` constants, its sea values, its
      layout canvas size).
   2. *Detection from the data.* Decide from what the data has, not from which set it is:
      alias lists of item names tried in turn (`RedLight` / `DimmedLight`), "if the layout has
      X", structural tests (the group with the readouts among two of the same name). This
      also works for unknown mods. Never branch on `ProfileId` where this is possible.
   3. *Profile settings* — the last resort, for what the data cannot express: a stand-in for
      a value a set lacks, a choice between readings the data cannot settle, a behaviour a
      pack expects of its engine. `ProfileSettings` reads OpenSH's own INI file per profile,
      `src/crates/opensh-app/profiles/<id>.ini` (compiled in; never in the data), then the
      user's override `<settings folder>/profiles/<id>.ini` next to the user settings file
      (`OPENSH_CONFIG`'s folder or the default one); user keys win. Sections and keys reuse
      the data's names where one exists, so the data value and its stand-in are one lookup.
   Every resolved value can carry its `Source` (`Data(path)`, `Profile(id)`, `User(path)`,
   `Default`) for logs and tests (`Resolved<T>`). Worked example:
   `profile::time_compression_limit` (`Main.cfg [TIME COMPRESSION]` in the packs; the stock
   profile's stand-ins).
4. **Who sees profiles.** `opensh-app` owns layering flags, detection and settings; the
   executables open the data, detect once, load the settings and pass plain values down.
   Lower crates (`opensh-sim`, `opensh-ui`, `opensh-render`, `opensh-audio`, ...) take
   values and options as arguments and never ask which set is running.

**How to add a per-set difference** (agents):
1. Look for the data that carries it (notes, `cargo run -p opensh-inspect`); if found, read
   it — done.
2. If the data shows it indirectly, write the detection (aliases, structure) next to the
   code that needs it, with a comment naming the sets and the note.
3. Only otherwise: add a key to each `profiles/<id>.ini` that needs it, with a comment saying
   why the data cannot answer and where the value comes from (data of another set, a note,
   a guess); read it in the executable with `ProfileSettings::get_*` (data first, as in
   `time_compression_limit`) and pass the value down. Add a unit test with the built-in
   settings and a real-data check per set.
4. Document the difference in the note of the format or content area.

**Profile keys** (2026-12-12; the files say why each exists and where its value comes from;
per pack: `notes/content/mods/oae-behaviour.md`, `notes/content/mods/gwx-behaviour.md`, from the audited mod-pack
documentation, ADR 0020). A key a profile lacks keeps OpenSH's default, which is stock's.

| Section, key | Meaning | stock | OAE | GWX |
|---|---|---|---|---|
| `[TIME COMPRESSION] EnemyDetected`, `AirEnemyDetected`, `CriticalDamage`, `RadioReport`, `3DRender`, `Maximum` | caps per situation (data: `Main.cfg` in the packs) | 8, 1, 1, 8, 32, 1024 | data | data |
| `[SENSORS] DisturbanceTime` | depth-charge disturbance of hydrophone and sonar (s); data first: the OAE global tuning file | 60 | data (60) | 60 |
| `[SENSORS] HydrophoneDeafOnSnorkel` | the player's hydrophone is deaf while the diesels run on the snorkel | false | true | false |
| `[REPAIR] EquipmentFactor` | equipment repair times × this | 1 | 60 | 60 |
| `[REPAIR] RealisticFactor` | repair times × this with `RealisticRepairTime` | 3 | 3 | 3 |
| `[TORPEDOES] FailurePeriods` | own impact / magnetic failure rates, `from:impact:magnetic` | (history) | 20/35 %, from 1940-07 10/20 %, from 1942-07 5/10 % | (history; KC values commented) |
| `[TORPEDOES] WaveDepthFailure` | shallow settings fail in a seaway, failed runs at 25 m | false | true | false |
| `[TORPEDOES] StormReloadWind`, `StormReloadDepth` | reloads stop from this wind (m/s) unless below this depth (m) | – | 15, 16 | 15, 16 |
| `[AIR] OxygenModel`, `RenewableFactor`, `BottledFactor` | the air aboard: stock CO2 build-up, or the packs' oxygen with bottles and its duration factors (`simulation/supplies.md`, "Supplies") | false (CO2, 40 h) | true, 3.5, 1 | true, 2, 2.5 |
| `[COMPRESSION RULES] RadioMessage`, `FogChange`, `FogChangeNearSurface`, `MinimumKey`, `DialogLaterCap`, `DialogResetHours`, `FatigueUpTo3DRender` | compression on a headquarters message, on fog changes, the Shift+N minimum, the contact dialog after the first, fatigue only up to `3DRender` (`simulation/attention.md`) | none | 16, 16, true, 128, 128, 6, false | –, 16, false, 128, –, –, true |
| `[CREW] IdleEnginesRest`, `FatigueImmune` | idle engine room as rest space; who the German Cross makes immune to fatigue | false, – | false, officers | true, all |
| `[REPORTS] RangeSteps`, `SmokeRange`, `SmokeGroup` | officers' ranges rounded; the smoke report's range and group size (`game/event-log.md`) | –, –, 2 | 50 m to 500 m … 2000 m beyond, 25 km, 2 | as OAE |
| `[REPORTS] ContactReportInterval` | least minutes between the player's contact reports | – | 55 | 25 |
| `[CAMPAIGN WORLD] InterceptOrders`, `Wolfpacks`, `BoatKillReports`, `GroundingFogLevel` | headquarters' intercept orders, the wolfpack and its lines, the other boats' sinkings radioed, fog level grounding the air bases (`campaign/living-world.md`) | false, false, false, – | true, true, false, – | true, true, false, 2 |
| `[RESUPPLY] PackTanker` | the packs' U-tanker rules instead of stock's | false | true | true |
| `[CAREER] TransferService` | `Basic.cfg [TIME] NbPatrolsInFlotilla` / `NbMonthsInFlotilla` hold back a transfer (`campaign/careers.md`) | false | true | true |
| `[LANGUAGES] DefaultVoice` | speech language when the settings file names none | en | de (German speech only) | de |
| `[KEYS] Aliases` | a pack command that does what a command OpenSH implements does (`PackCommand:Command`; `game/controls.md`) | – | `Watch_officer:Rise_UZO`, `Watch_officer_end:Lower_whole_UZO` (the file's "UZO to / from bridge") | – |
| `[KEYS] Fixed` | keys the pack's patched game handles outside its keyboard file, put on the command where the file gives it none (`Command:Key`; `game/controls.md`) | – | `Request_New_grid:Shift+M`, `Toggle_minimum_compression:Shift+N` | `Toggle_minimum_compression:Shift+N` |

The executable resolves them in `opensh::profile` (`CompressionLimits::load`, `load_tuning`)
and hands plain values down (`opensh_sim::SimState::set_tuning`).

**Consequences:**
- Users can run small mods over any set without copying it, and see what a layer changed.
- Code keeps working for unknown mods as long as steps 1–2 are used; profile keys are rare
  and each one is documented.
- Detection costs one small read of two files (milliseconds).
- The game opens its data with `opensh_app::data::open_layers` (`--mod`, `--profile`;
  `session::open_vfs` is a thin wrapper kept for tests) and takes its time-compression
  limits and optics from the data set (`documentation/game/data-profile.md`, "Data profile").
