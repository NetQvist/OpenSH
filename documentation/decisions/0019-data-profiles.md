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
     GWX 12000 (`notes/formats/menu-ini.md`);
   - confirming signal: `data/Cfg/Main.cfg`, shipped by the packs only
     (`notes/content/rules-career.md`); agreement gives `Confidence::Confirmed`, otherwise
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

**Consequences:**
- Users can run small mods over any set without copying it, and see what a layer changed.
- Code keeps working for unknown mods as long as steps 1–2 are used; profile keys are rare
  and each one is documented.
- Detection costs one small read of two files (milliseconds).
- `opensh`'s own `session::open_vfs` duplicates `opensh_app::data::open_vfs` and has no
  `--mod`; the game switches over when it adopts the flag.
