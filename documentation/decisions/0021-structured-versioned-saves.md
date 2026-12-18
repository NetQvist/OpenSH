# 0021 — Save games are structured, versioned documents

**Status:** Accepted (2026-12-12, the observer's decision); amended to JSON (the
observer's decision; "Amendment: JSON" below).

**Context:** The original game's saves are not documented here and are not a model:
OpenSH saves must not be memory dumps (raw structs, pointers, padding, layouts that change
with the build). OpenSH already writes a career save as a text file in the shared INI
dialect with a `Format` key (`documentation/campaign/careers.md`, "Career save file"); a newer
`Format` is refused. Mid-patrol saves (the running simulation, the map drawings, the
messages) do not exist yet. Saves outlive builds: a player's career must keep loading
after the engine changes.

**Decision:**
1. Every save file is a structured, self-describing document: named fields, units in
   the field's documented meaning, no raw memory, no struct layouts, no pointers or
   indices into runtime tables. References to game data are by the data's own names
   (class names, type names, grid names), never by load order.
2. Every save carries a format version (`Format`) and the data profile it was made with
   (stock, OAE, GWX, plus the mod layers). Loading a save from another profile is refused
   with a clear message unless a later decision allows it.
3. Versioning: each format change bumps `Format` and adds one upgrade step
   (`N → N+1`) that rewrites an older document to the next format. Loading runs the steps
   in order up to the current format. Old steps are kept (with a test fixture of each old
   format) for as long as that format is supported. A save newer than the build is refused,
   never guessed at.
4. Unknown fields are ignored on load (forward-tolerant within a format) but are never
   needed for correctness; fields a format requires are checked and a missing one is an
   error naming the field.
5. Mid-patrol saves follow the same rules: a structured snapshot of the simulation state
   (units by data class and name, positions in the data's map metres, orders, damage,
   crew, stores, the random seed and its position) built from explicit save types, not by
   dumping the sim's tables. The sim's internal layout may change without changing the
   save format; the save types map to and from it.
6. Saves are written atomically (temp file, then rename) and a damaged or partial file is
   refused, never half-loaded.

**Development phase** (the observer's decision, 2026-12-12): until most of the
implementation is done, every save kind stays at **Format 1**, the base version. Layouts may
change freely meanwhile without bumping `Format`; there are no upgrade steps and no
old-format fixtures, and saves of older development builds are refused, not migrated. The
upgrade machinery exists and is tested on a synthetic schema. `Format` stays 1 until the
observer says versioning starts; from then on each format change bumps it and adds an upgrade
step (point 3).

**Amendment: JSON.** Saves are JSON documents, written and read with `serde` and
`serde_json`, in place of the INI dialect the first version used:
1. One JSON object per save file: the header members at the top level (`format`, the
   version number of point 2 and 3; `kind`; `profile` and `layers`; `build`; `written`)
   and the kind's own members beside them (a patrol save: `patrol`, `sim`, the game's parts
   and a career patrol's `career` with its career; a career save: `career`; a replay:
   `replay`, `orders`, `requests`, `hashes` and its start).
2. Pretty-printed and human-readable, keys in sorted order (the same state gives the same
   text). Floats round-trip exactly (`serde_json`'s `float_roundtrip`); infinities and NaN
   are the strings `"inf"`, `"-inf"`, `"NaN"`.
3. The state types derive `Serialize` / `Deserialize` themselves; a field the rebuild or the
   data sets again is `#[serde(skip)]`; a type that cannot derive (shared tables, `Arc`
   handles, values loaded into what the rebuild made) has a thin saved mirror type.
   Point 5 stands: the format is the save types' field names, which a refactor of the
   tables behind them must keep or upgrade.
4. Point 4 becomes: unknown keys are ignored; a missing key takes its default
   (`#[serde(default)]`), so a save of the same format that lacks a newer field loads; a
   value of the wrong type is an error naming its path (`sim: units[3].body: ...`).
5. Point 6 stands; a cut-off file fails the JSON parse and is refused, so the INI version's
   end marker and checksum are gone.
6. The INI saves of earlier builds do not load and are not converted: they are refused
   with a clear message ("this career save is in the old text format of an earlier build
   and cannot be loaded"). No reader of
   the old format is kept: it was the whole hand-written per-field code this amendment
   removes, and every such save was a development file (the development phase below).

**Consequences:** A little more code per saved thing (save types and their conversions,
an upgrade step per format change, fixtures per old format). Saves stay readable,
diffable and debuggable, survive engine refactors, and old careers keep loading.
