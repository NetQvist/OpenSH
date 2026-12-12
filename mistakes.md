# Mistakes log

Record every mistake made while working on OpenSH: what happened, why, and how it was fixed.
When a pattern is clear, turn it into a rule in the relevant `instructions/*.md` file and
remove the entry here (note the migration in the commit message). Keep this file short.
Don't keep a history of migrated or removed entries here (no "migrated on …" remarks): git
has the history. With no open entries, the section just says _None._

## Format

```
### YYYY-MM-DD — short title
- What happened:
- Cause:
- Fix:
- Prevention / migrated to:
```

## Open entries

### 2026-12-12 — debug print left in a real-data test; wrong rustfmt edition
- What happened: a sinking test kept a temporary `println!` of the fires until the final
  check; running `rustfmt` on single files without `--edition 2024` rejected let chains.
- Cause: probes written into the test while tuning; bare `rustfmt` defaults to edition 2015.
- Fix: removed the print; formatted with `rustfmt --edition 2024 <files>`.
- Prevention / migrated to: (open) grep a change for `println!`/`dbg!` before reporting;
  format single files with the workspace edition.

### 2026-12-12 — equipment slots assumed mesh-less
- What happened: the GWX type VIIC of June 1941 had no deck gun, so F10 fell back to the
  bridge eye; GWX attached only 11 of the 45 dated deck guns of the playable boats.
- Cause: the model builder made mount points only of mesh-less nodes (`dat.md` said slot
  nodes have no mesh); some GWX hulls give the `cfg#M01_…` slot an undrawn mesh. Missing
  mounts were logged at debug level only, and no test checked the `.eqp` against the model.
- Fix: every `cfg#` node is a mount point; `real_units_playable_guns_by_date` checks each
  playable class's dated deck gun on all three sets.
- Prevention / migrated to: (open) a rule read off stock data needs its mod-set count
  before code relies on it; check assembled equipment against the `.eqp`, not by eye.

### 2026-12-12 — hull foam laid on the undisplaced sea, shadowed and drawn as floating sheets
- What happened: in a playtest the boat's wash showed two flat grey-white sheets beside the
  hull with dark water between, reaching past the bow.
- Cause: the shader's bow wave and side wash were laid on the undisplaced sea grid (the
  waves' horizontal displacement slid them off the hull), started only 0.9 m inside the
  computed waterline and faded in ahead of the stem; the hull's shadow on the foam read as
  dark water; two wide lanes of flat grey particle sheets floated over the band, their
  streaks reaching ahead of the stem; the band was solid white (saturated), so it looked
  like paper.
- Fix: band on the displaced surface point, foam from the centre line out, fade-in at the
  stem, broken fill, foam in shadow lifted, one low puff lane per side kept behind the stem,
  wash level of detail by distance; `gpu_wake_hull.rs` and the `wake.rs` unit tests pin it.
- Prevention / migrated to: (open) judge sea effects from the owner's camera angles and in
  a sea with long waves, not only in a calm sea from the default view.

### 2026-12-12 — a combat side effect read as a propulsion bug
- What happened: `real_map_navigation_course` failed on OAE and GWX (the boat made about
  1.4 kn at Full); the suspects were the mods' propulsion values and the thrust law, but the
  physics reaches every telegraph speed on all three sets.
- Cause: the mod packs arm the slice's merchant; its deck gun shelled the surfaced boat from
  about 30 s and wrecked the engines and the engine-room crew. The test assumed stock's
  unarmed merchant.
- Fix: `real_map.rs` orders the AI guns to hold fire; `real_submarine_telegraph_speeds`
  checks the speeds per class directly.
- Prevention / migrated to: (open) when a real-data scenario test misbehaves on one data
  set only, print the unit's events (hits, damage, crew) before suspecting the physics.

### 2026-12-12 — guard hook false positives during game wiring
- What happened: the guard blocked three harmless commands: a read-only `sed -n` loop whose
  file name came from a `${...}` expansion; an inline Python doc edit whose replacement text
  named the `OPENSH_MODS`/`OPENSH_PROFILE` variables; running the built game binary from
  `target/` with `--data ../assets/stock` (only `cargo run` is allowed). The provenance
  audit (2026-12-12) hit the same family: a read-only inline Python check that `open()`ed
  note files and mentioned `assets/` in its text was blocked as a write; so was an inline
  Python note edit whose replacement text named `assets/`, and an `xargs -0 grep` over a
  listing of data files.
- Cause: the hook cannot resolve expansions, treats any mention of a data variable or of
  `assets/` in a script that calls `open()` as a possible write, and allows data paths only
  for `cargo run`/`cargo test` and allowlisted read-only commands.
- Fix: Grep instead of the loop; the doc edits as scripts in the scratchpad taking the file
  as an argument, or with the Edit tool; `cargo run --release` for every screenshot; for
  checks over the data, first make a read-only listing (`find ... -printf` into the
  scratchpad), then let the script read only the scratchpad file, and count matches with
  the Grep tool.
- Prevention / migrated to: (open) same family as the guard item in `status.md` "Next up".

### 2026-12-12 — tube lamp cells guessed instead of read
- What happened: the optic pages' tube lamps showed grey for loaded tubes; the observed
  lamps are green.
- Cause: the lamp's three bitmap cells were mapped by a guess (0 green, 1 red, 2 dark)
  marked Likely, never checked against the bitmap.
- Fix: the cells read from the sheet are grey, red, green; `Tubes::update` maps loaded to
  2, reloading to 1, empty to 0.
- Prevention / migrated to: (open) read a state bitmap's cells before mapping states to
  them; "Likely" mappings of art need a look at the art.

### 2026-12-12 — data path held in a shell variable tripped the guard
- What happened: a loop that kept `cargo run ... --data ../assets/stock` in a shell variable
  was blocked by the asset guard hook.
- Cause: the guard reads the command text; a variable hides that the data is read only by
  `cargo run`, so it is treated as a scratch read of the data.
- Fix: every `cargo run`/`cargo test` with a data path spelled out literally.
- Prevention / migrated to: (open) same family as the guard item in `status.md` "Next up".

### 2026-12-12 — guard hook blocked rustfmt over a file list
- What happened: `rustfmt $(git status … | awk …)` (formatting only the files an agent
  touched) was blocked as a possible write to a protected path.
- Cause: the hook cannot resolve the command substitution, so it cannot see the files.
- Fix: list the files, then run `rustfmt` with them written out.
- Prevention / migrated to: (open) same family as the entry above.
