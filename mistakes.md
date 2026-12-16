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

### 2026-12-16 — a UI commit reverted two other sessions' committed work
- What happened: 35fcb15 (help pages) also carried older versions of e96c6f8's perf files
  (collision, detail, physics, waves, the broad test, two docs) and of d427b35's underwing
  stores, undoing both in HEAD; `missing.md` got item 13 back.
- Cause: the commit was made from a stale shared index, with entries for files that weren't
  the session's own; `git show --stat HEAD` after the commit wasn't checked.
- Fix: 78c4e7e restored the underwing stores, 439c7c6 removed item 13 again, 2443c73 restored
  e96c6f8's files unchanged from the working tree.
- Prevention: commit only with `git commit -- <your files>`; before committing check that
  `git diff --cached --stat` lists only your files, and after it, that `git show --stat HEAD`
  does too (`instructions/git.md`, "Staging").

### 2026-12-15 — the torpedo icons drew the whole sprite sheet at the top left
- What happened: with torpedoes running outside the optics pages, the event camera's
  icons showed a tall stack of every torpedo picture at the top left.
- Cause: `event_cam::icon_row` took the first crop on the sheet as the row height; in all
  three sets that is the optics' `Torp6` with `Crop 0=0,0.816406,1,1` (height 1, the whole
  sheet). Its test checked only the number of icons, not their size.
- Fix: only crops below the sheet's full height are rows; `real_eventcam_layout` checks
  each icon is one row high at its step.
- Prevention: when reading a value "from the first item that has it", check what the first
  item in each set actually is, and test the drawn size, not only the count.

### 2026-12-15 — a fitted eye offset put the watch officer in the middle of the bridge view
- What happened: the bridge eye sat 0.3 m to port of the conning-deck dummy
  (`BRIDGE_EYE_FIT`, "fitted to the observation": the UZO said to stand 18° left of the
  dummy). The data has the UZO straight ahead of the dummy; the offset moved the UZO off
  the middle and the watch officer in front of the eye, his cap filling the binoculars.
  The type II hulls' own lower `conning_deck` dummy also took the eye into the tower.
- Cause: the fit was made against a render, not checked against the model's own geometry
  (the UZO's bounds against the dummy); the first matching dummy was taken.
- Fix: the eye is the highest conning-deck dummy itself; the officer scans outboard; men in
  the eye's way are not drawn at the bridge stations; `real_bridge_crew` checks the views.
- Prevention: before adding a fitted offset to a data point, measure the data's geometry
  from that point (here: the UZO's bearing from the dummy, and the clips that face it).

### 2026-12-15 — an A/B pair built in one target dir came out identical
- What happened: two `git worktree`s (A = HEAD, B = HEAD + a patch) built into one
  `CARGO_TARGET_DIR`; B "finished in 0.27 s" and its binary was A's.
- Cause: cargo names a path package's outputs without its folder, and B's patched files
  were older (written before A's build) than A's outputs, so B counted as fresh.
- Fix: touched B's changed files and rebuilt; `cmp` of the two binaries.
- Prevention: one target dir per worktree, or touch the patched files before building
  the second; `cmp` the two binaries before measuring.

### 2026-12-15 — scripted edits turned LF sources into CRLF
- What happened: Rust, WGSL and doc files edited with a Python `open(p).read()` /
  `open(p, 'w').write()` round trip came back with CRLF line endings on every line (git
  warned "CRLF will be replaced by LF"); a doc already checked out with CRLF did not match
  an LF search string.
- Cause: Python's text mode on Windows writes `\n` as `\r\n`; the working copies mix LF
  and CRLF (`core.autocrlf`).
- Fix: rewrote the files in binary with `\r\n` → `\n`; later edits read and write bytes and
  keep each file's own line endings.
- Prevention: script edits open files in binary (or `newline=''`) and keep the file's
  endings; check `git diff --stat` for whole-file changes after a scripted edit.

### 2026-12-15 — a blend rule fitted to "about" values left the crew boxes 6 levels dark
- What happened: the crew page's half-black boxes were read as "half of the encoded value"
  from loose ranges on the screenshots; OpenSH's boxes then stayed about 6 levels darker
  than the original's on all eight crew screens.
- Cause: the item's `TexFmt=0x5` (pictures in 4 bits per channel: alpha 127 is 7/15) was
  ignored; the screenshot values were compared with a guessed background, not pixel for
  pixel with our render.
- Fix: `TexFmt=0x5` pictures load in 4 bits (`assets::to_rgba4`); measured against our own
  render of the same page (same background picture), the boxes now match within a level.
- Prevention: measure a look on the same pixels of our render and the screenshot (where
  the background matches), and fit the ratio, before settling on a blend rule.

### 2026-12-15 — a layout group drawn although its frame covers it
- What happened: the stock periscopes' and the UZO's lens rims were darker and wider than
  the original's; the HUD test's see-through threshold had been lowered to 12 to pass.
- Cause: every visible item of the page was drawn, so the day surround (`Black`, `Filter`)
  shaded the lens under the frame's own soft rim a second time. Lowering the test threshold
  hid it.
- Fix: the surround of a page with its own frame picture is placed but not drawn; the test
  checks the rim against `1 - alpha` of the frame.
- Prevention: when a look test needs a looser bound, measure the pixels against the data's
  texels first (`notes/observed/ui/ui-blending.md`).

### 2026-12-15 — a shader edit failed only at pipeline creation
- What happened: `shadow.wgsl` got a second vertex entry that called the first one, then a
  helper named `cast`; both builds compiled and the viewer died at start-up with "shadow.wgsl
  parsing error" and no detail.
- Cause: WGSL forbids calling an entry point and reserves `cast`; Rust builds never parse
  the shaders.
- Fix: a plain helper function (`place_caster`) both entries call.
- Prevention: after a shader edit run one `gpu_*` test of the pass (it parses and validates
  the module) before building the viewer or the game.

### 2026-12-15 — a patch applied to a private copy inside the repository did nothing
- What happened: a private copy under `tools/local/` (HEAD plus one agent's hunks) was
  patched with `git apply` from inside it; the command printed nothing and changed
  nothing, and the "after" binary was built from HEAD alone.
- Cause: run in a subfolder of a repository, `git apply` treats the patch's paths as
  outside the current folder and skips them without an error.
- Fix: `patch -p1` in the copy; check a changed line in the copy before building.
- Prevention: after preparing a private copy, grep it for one of the changes before a
  build or a measurement.

### 2026-12-14 — a build started while another agent held the bench lock
- What happened: a profiling agent checked for `tools/local/bench.lock` with `ls`, read
  the holder's file in the output as "no lock" and built anyway, during another agent's
  timed run; its own A/B runs were later overlapped by its own build between two runs.
- Cause: a manual look instead of a wait on the folder; the build loop waited only until
  the lock was free once, not for its own runs to end.
- Fix: every build and run starts after `until [ ! -d tools/local/bench.lock ]; do sleep
  5; done`; builds wait for the agent's own benchmark to finish.
- Prevention / migrated to: `instructions/test-speed.md` (the lock) — wait on the folder,
  never glance at it; don't build during your own benchmark.

### 2026-12-14 — identifiers ending in "sh" and a digit tripped the name check
- What happened: sprite layers named "Wash" plus a number were flagged by
  `tools/name_check.py` as the forbidden abbreviation.
- Cause: a word ending in "sh" followed by a digit reads as the abbreviation.
- Fix: renamed to `WashA`/`WashB`/`WashC`.
- Prevention: no digit straight after a word ending in "sh" in identifiers or text; run the
  checker before handing over.

### 2026-12-14 — every ship lost in a career patrol was the player's kill
- What happened: the soak found renown at −17 470 in a GWX career: groundings, mine losses,
  ships rammed by escorts and own-side ships lost to mines were all counted as the player's.
- Cause: `CareerRun::count_kills` counted every dead ship unless another boat's torpedo
  struck it, instead of attributing deaths from the events as the mission script did.
- Fix: one tracker, `opensh_sim::credit::PlayerCredit`, used by both.
- Prevention: credit, blame and attribution come from the events that caused them, through
  the shared tracker (`instructions/shared-code.md`).

### 2026-12-14 — loading a patrol undid parts of the saved state
- What happened: the soak's save → load → continue checks found a loaded patrol drifting
  from the saved one: the weather, sea and visibility were set up anew, `seabed::install`
  wiped the restored floor samples, the air bases, the air date and the launches waiting for
  take-off were not saved, and a ship that joined later came back with another
  depth-charge fit (rebuilt with the patrol's start date) and refused to load.
- Cause: the start-of-scenario preparation ran unchanged after a restore, and state added
  by the campaign at run time (`spawn_group`, the air sessions) was not in any section.
- Fix: `sky::is_restored` guards the weather and visibility; `SeabedState::set_source`
  keeps rows unless it replaces a source; `AirState` saves bases and date; `AirPatrols`
  saves `pending`; escort launchers load as saved.
- Prevention / migrated to: run `tools/soak.py` (it checks five save points a patrol) after
  touching saves, the scenario preparation or anything the campaign adds at run time.

### 2026-12-14 — a baseline run built half-edited sources
- What happened: a background `cargo test` meant to measure the code before a change was
  still compiling when the first edits landed; it built a mix (a uniform struct grown on
  the Rust side, not in the shader) and an unrelated test failed, which looked like a
  regression of the old code. An experiment switch `VAR=` (empty) also counted as set.
- Cause: the build reads the sources when it reaches the crate, not when it starts;
  `std::env::var_os` is `Some("")` for an empty variable.
- Fix: reverted, waited for the baseline, re-ran it; unset variables instead of emptying.
- Prevention / migrated to: wait for a background build of a crate before editing it, or
  measure the baseline from a `git worktree` of `HEAD` (same target dir, the dependencies
  are reused).

### 2026-12-14 — moving the camera moved the crew
- What happened: the crew in the rooms and on the bridge changed with the camera: men
  switched clips and turned when the eye came near or looked at them, their eyes followed
  it, everyone in a tilted room shifted when the eye or the free camera moved, and the
  bridge watch and an unshown room's men froze while not drawn; the first fix advanced
  every room's crew every frame, which the observer ruled wasteful (no animating rooms the
  player is not in).
- Cause: camera state fed crew state: the graphs' `Camera on` was set from where the eye
  looked and the eyes aimed at it; the room tilted about the eye, so the crew's place
  depended on it; the crew advanced inside the draw (`InteriorView::prepare`, `Crews::draw`
  after the range and hidden-boat returns), so being drawn decided whether it moved on.
- Fix: the crew records the game's cues every frame (`CrewTimeline::record`, cheap) and is
  brought up to the game's time only when drawn, on a fixed 0.1 s lattice of game time
  (`catch_up`: graphs, clip timelines, walks; then `pose`), so drawn-always and
  drawn-just-now show the same; the hanging items likewise over the recorded hull motion;
  `Camera on` never holds, the eyes look ahead; the room tilts about its origin with the
  eye riding along; drawing only places and hides. Tests
  `crew_poses_and_places_do_not_follow_the_camera`, `a_room_not_shown_does_no_animation_work`,
  `deck_crew_state_does_not_follow_the_camera`.
- Prevention / migrated to: `instructions/code-conventions.md`, "Camera state never feeds
  world state".

### 2026-12-14 — the sea's patterns moved with the camera
- What happened: the hull's foam breakup (and the rain rings, the caustics under water)
  slid with the render origin, which follows the focused unit and the free camera; the
  hull map's texels snapped to the render frame; wake trail samples fell wherever a
  snapshot happened to arrive, so their shape depended on the frame and publish rate.
- Cause: noise hashed from render-frame coordinates (`p + camera_pos`), which are not world
  coordinates; trail sampling "at the first snapshot ≥ 5 s after the last".
- Fix: periodic noise plus the origin reduced by its period in `f64` (`wake::flow_offset`,
  `gpu::pattern_anchor`); the hull map centred on its hull; trail samples on a 0.25 s
  lattice of simulation time, interpolated between snapshots. Tests compare renders from
  two render origins and trails from three snapshot rates.
- Prevention / migrated to: `instructions/code-conventions.md`, "Camera state never feeds
  world state".

### 2026-12-13 — pitch changes never reached the mixer
- What happened: every looping voice kept the pitch it started with: the own boat's engine
  sounded the same from Ahead Slow to Flank (stuck near 0.5, the pitch at the first few rpm),
  other ships' engines likewise; only a restart (inside ↔ outside, diesels ↔ motors) moved it.
- Cause: the mixer's `SetPitch` set a ramp that nothing advanced (gain and fade ramps were
  advanced per block, the pitch ramp was not); the tests checked the start pitch and the
  sound map's curve, never a pitch change through the mixer.
- Fix: the pitch ramp advances per block; `Mixer::voice_pitch` and a mixer unit test; an
  end-to-end real-data test from the simulation to the mixer rate per telegraph order.
- Prevention / migrated to: test a control's effect at the output (the mixer's state), not
  only the value handed to it.

### 2026-12-14 — a three-way merge of a private copy conflicted on whole files
- What happened: porting edits from a private HEAD copy (`git checkout-index`) into the live
  tree with `git merge-file` reported every CRLF file as one big conflict.
- Cause: the live files had CRLF line endings, the HEAD and copy versions LF.
- Fix: normalise all three to LF before `git merge-file`, restore CRLF after.
- Prevention / migrated to: normalise line endings before any `git merge-file`.

### 2026-12-14 — parallel model builds were no faster than the serial load
- What happened: building the loading screen's models on one thread per core, each worker
  with a fresh `AssetCache`, took as long as the serial load; and a profiling load
  "hung" for 520 s (most likely a minimized or hidden window: minimizing reproduces a load
  that stops until the window is restored; not reproduced otherwise in 11 OAE loads).
- Cause: every fresh cache scanned the whole library to build its library index (about 1 s
  per worker on the mod packs); a minimized window gets no redraws, and the loading steps
  ran only in redraws.
- Fix: workers fork one cache whose library index is built first (`AssetCache::fork`,
  `unit::warm_library`); the loading steps also run from `about_to_wait` while the window
  has no size.
- Prevention / migrated to: `instructions/shared-code.md` (fork a warmed cache per worker);
  `documentation/game/loading.md`.

### 2026-12-14 — a "submit" time that was mostly `encoder.finish`
- What happened: `submit_ms` (0.55–0.85 ms) was read as the cost of `queue.submit` and
  its cause was looked for in the queued writes; it was wgpu encoding the recorded passes.
- Cause: the timer started before `encoder.finish()`, and since wgpu 25 passes are only
  recorded until `finish`, which does the encoding.
- Fix: `finish_ms` and `submit_ms` timed apart (`documentation/rendering/frame-survey.md`).
- Prevention / migrated to: time one call per column; check a column's start and end before
  ranking by it.

### 2026-12-15 — y-up positions flipped with the stock height on a wide page
- What happened: the crew screen's tower pictures sat 312 canvas px too high on GWX, whose
  barracks page is on the 1920 × 1080 canvas.
- Cause: the towers' `Pos` (y-up) was turned top-down with 768, the stock canvas height,
  not the page's (`Tree::canvas`).
- Fix: the crew page adds the page canvas' extra height (`Crew::show_tower`); the real-data
  test measures the tower against a layout box on all three sets.
- Prevention / migrated to: flip y-up positions with the page's own canvas height; test
  placements on every set, never stock alone. (The dockyard's `section_picture` still uses
  768: check its page's canvas.)

### 2026-12-16 — a whole-file `git add` committed another session's paragraph
- What happened: the live-rows commit carried a paragraph of `documentation/simulation/core.md`
  about another session's unfinished change (removed units' tracks freed).
- Cause: the file held only my hunk when checked, and the other session wrote to it in the
  minutes before `git add documentation/simulation/core.md`.
- Fix: a follow-up commit took the paragraph back out; their working copy kept it.
- Prevention / migrated to: when another session works in the same crate or docs, stage
  every file as a patch of the hunks checked (`git apply --cached`), docs included, and
  read `git diff --cached` just before committing.

### 2026-12-16 — `soak.py --no-build` built the working tree into a baseline's folder
- What happened: an A/B of two worktrees ran the same code twice (identical state dumps that
  proved nothing); the times showed it, the baseline as cheap as the change.
- Cause: with a fresh `--out` there was no stamp of a built binary, so `--no-build` quietly
  built from the default `--src` (the working tree) into the baseline's target folder.
- Fix: the A/B rerun with `--src <worktree>/src` per build.
- Prevention / migrated to: `tools/soak.py` now fails on `--no-build` without a stamp; an
  A/B gives every build its own `--src`, `--target-dir` and `--out`.
