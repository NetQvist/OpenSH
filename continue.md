# Continue: OpenSH state for the next session

Hand-off note, 2026-12-16. Not part of the documentation; update or remove it as work moves on.

## Read first

1. `CLAUDE.md`: the hard rules. In short:
   - Never name the original game (`python tools/name_check.py --all` must exit 0, not 2).
   - No decompilation, disassembly or binary-code analysis of the original. Mod-pack docs,
     configs and comments are allowed for behaviour only (ADR 0020, 0024).
   - `assets/`, `$OPENSH_GAME`, the observation folder and the mods folder are read-only.
   - Paths are relative or come from environment variables.
   - Always use the asset data (main rule); constants only where no set's data has it.
   - Update docs, notes, instructions and `mistakes.md` in the same change as the code.
2. `mistakes.md`, then the instruction files the task needs (`instructions/README.md`).
3. `documentation/missing.md`: **the work list**, ranked, with the questions for the observer
   at the end. `documentation/status.md`: what exists. `documentation/open-values.md`: our
   own choices waiting for observation.

## Where we are

- The game is feature complete in breadth (all but movies, multiplayer and the mission editor,
  which are out of scope until asked for). Work is now filling gaps from `missing.md` and
  matching the observations.
- `main` equals `origin/main`; the last round is committed and pushed (see `git log`).
- Recent rounds: mission fit dates and air groups, aircraft torpedoes (GWX), land-site near
  misses, survivors counted, radio direction finding for air patrols, help pages from the data
  (F1), credits page; land-site and cargo files read ahead (no reads on the sim thread); the
  event camera's torpedo icons cut to one row; a heavily flooded boat blows her tanks dry.

## Open items

- **Career soak** (`opensh::stress_soak stress_soak_career_patrol`, real data):
  - The observer decided: a combat loss is a valid outcome (`ended=lost_in_combat`, cause
    printed); only engine faults fail. Stock 1940, 1942 and 1943 (seed 1) pass.
  - OAE 1943:1 passes (lost in combat to a destroyer 175 km off Brest; "InBase" after a
    loss is the soak's label, not a docking). Its save round trips are fixed (joining
    traffic keeps its fit date). Heap growth is down to +2.4 MB per simulated day (was 5.5):
    sparse sensor track rows, and every system frees a unit removed for good
    (`SimState::release_units`). The heap is flat while the patrol is quiet; what is left
    follows the traffic, plus about 6 KB of fixed-size row per unit ever streamed in (only
    sparse or boxed tables would free it). Open: spent torpedoes and sunk ships still in a
    group keep their rows; removed ships' searchlights and survivors' lifeboats were not
    checked (`documentation/simulation/core.md`, "Long patrols").
  - Two GPU wake tests in opensh-render fail at HEAD (the other session's effects work):
    `gpu_wake_foam_shows_pale_from_below`, `gpu_hull_wash_hugs_the_hull_in_a_choppy_sea`.
  - Not finished (cut at 90 min wall on a loaded machine, no fault seen): OAE and GWX 1940
    and 1942. GWX 1943 never ran. Run them one or two at a time.
  - Side finding: the pumps keep running with a flat battery.
- **`real_combat_game_deck_gun_action`** fails on OAE (its armed merchant fires first and
  wrecks the deck); the test is meant for stock.
- **Stock land sites:** the no-reads patrol test meets land sites only on OAE and GWX; a stock
  route past coast batteries is not covered.
- **Full real-data run:** `python tools/test.py full` (all three sets). Last run before the
  latest fixes: 429/435; five fixed since, the soak above remains.
- **Interface round (2026-12-15/16):** the observer's answers on the crew squares, map
  editing, attack map, damage page, HUD strip, help page and credits are in
  `notes/observed/` and implemented. Open: does double-clicking a gun's name send the
  bridge watch below; the crew's flooding work rate (0.03 m3/s, ours) needs one observed
  Flooding Recovery time for a room of known size.
- **Another session** works on effects (render, app spray/effects, ocean, sim wave physics)
  in the same tree: never stage its files; stage mixed docs (`missing.md`,
  `open-values.md`) row by row. Run it on a clean
  `git archive HEAD src tools` copy (`tools/local/fullrun`, `CARGO_TARGET_DIR=F:/build/full`,
  `RUSTC_WRAPPER` unset if sccache errors).
- **Questions to the observer** (end of `missing.md`): among them the six crew-arrangement
  squares, deck cargo on deck or hidden, one room's crew repairing two items at once or in
  turn, which help section opens first, whether the credits scroll and how fast, the alarm
  interrupt, the flag flip-book.
- **Replays:** made opt-in (`[Replays] Record=1`, a Graphics options row; `--record`/`--replay`
  always work). If the observer meant a build feature instead, change it.

## Next work (from `missing.md`, most value first)

1. Data presentation remainder: the clear-weather cloud colour, cloud dome mesh, eject effect,
   flak and aircraft effects.
2. Daylight against the observed series: twilight sea, day sea away from the sun, the tower's
   lit sides, overcast hulls, the 21 h hull.
3. Mission keys remainder: the drawn model and a submarine's torpedo fit by fit date; report
   intervals.
4. Campaign air rules (two left), academy manuals and the rest of the help, OAE's underwing
   stores, radar/decoys, weather and sea, rendering "not yet", settings, 2D quality, keys,
   interiors.
5. When out of work: measure and improve performance.

## How the coordinator works

- Agents in parallel, each on its own `CARGO_TARGET_DIR=F:/build/<task>` (deleted when done),
  headless and quiet (`OPENSH_QUIET=1`), testing only their own changes, never committing,
  never `git add -A`, never stashing, listing their lines in shared files. Briefs open with
  the remake framing (`instructions/agents.md`).
- Commit round: build a private index (`GIT_INDEX_FILE=tools/local/all-index`, `git read-tree
  HEAD`, `git add -A src documentation notes instructions mistakes.md tools/README.md
  tools/*.py CLAUDE.md continue.md`), check that no CRLF-only controllers file, `.orig` or
  `target/` is staged, snapshot it with `git checkout-index` into `tools/local/wtc`, gate there
  (fmt, clippy `-D warnings`, `cargo test --workspace --lib --tests` with stock data,
  `name_check --all`), then commit with `--msg`/`--staged` name checks and push (never force).
- Never commit `opensh-formats/src/controllers.rs`, `controllers/schema.rs` or
  `controllers/schema_table.rs` (CRLF-only diffs).
- A recurring gate failure: `opensh-render/src/gpu.rs` `sizes_match_wgsl` when a uniform
  gains a field; check the WGSL struct and update the size.
- Clean `F:/build` of finished agents' folders each round.
