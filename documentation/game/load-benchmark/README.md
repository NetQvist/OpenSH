# Game: the load benchmark

What the player waits for outside the rendered frame and the simulation tick: start-up to
the main menu, loading a mission, a career patrol or a save, going back to the menu,
saving; the data read for it, the memory it leaves, the loading screen's stalls. How it is
measured, the baseline and what was found. The frame itself: `rendering/frame-cost.md`;
the tick: `simulation/core.md`, "Performance"; the loading steps: `game/loading.md`.

## The benchmark

`--bench "<steps>"` (window only) carries out steps separated by `|`, one per redraw, and
prints `bench-…` lines on stdout:

| Step | Does |
|---|---|
| `launch:<menu script>` | from the main menu, the menu script's launch (`game/front-end.md`, "Front end"), then waits until playable |
| `play:<n>` / `idle:<n>` | draws n game / menu frames; prints their frame times and the sound device's cost |
| `save:<name>` | saves (`--save-anywhere` lifts the save rules), prints its time and size |
| `menu` | Exit To Menu; times leaving the game and the menu's first frame |
| `load:<name>` | loads the save from the saves folder, waits until playable |
| `mem` | a memory line now |
| `exit` | ends the run (added at the end) |

A `wait` comes first (the menu shown, or a direct start loaded). The lines:

- `bench-mark <ms> <name>`: from the process start (data open, settings read, sound open,
  renderer made / ready, window open, menu shown).
- `bench-load <ms> <name>`: from the load's start, each the first time it is reached
  (previous game left, scenario read, land data and HUD, game made, models in, stations in,
  land in, playable).
- `bench-time <ms> <name>`: a measured duration (cloud map, HUD, game made, first sea, save
  capture / compose / write, save file read, leave game, menu shown).
- `bench-part <ms> game made: <part>`: the parts of `Game::new` over 5 ms; `bench-slow
  <ms> <name>`: main-thread load work over 30 ms in one step (model upload steps, the
  preload's HUD and rooms uploads, the deck crews, land steps).
- `bench-loadframes`, `bench-play`, `bench-idle`: frame times (mean, p50, p95, p99, max,
  frames over 33 and 100 ms); the loading screen's frames are what the player sees
  stall (a step plus its drawing).
- `bench-audio <step>: mixer_ms wall_ms mixer_pct audio_frames`: time in the sound
  device's callback (mixing; `opensh_audio::device_cost`) during the step.
- `bench-io <label>`: the data access since the last line (`opensh_vfs::stats`): root
  indexes (each `Vfs::new` walks the data folders) and their time, files read and their
  megabytes, files read more than once and the megabytes read again; `bench-reread`
  lists the files read most often again; `sim_reads`, the reads on the simulation thread
  since the start (`game/threads.md`, "Data on the simulation thread": 0). Load-independent:
  use it for decisions.
- `bench-mem <label>`: private bytes, GPU memory, and in a `memtrack` build the heap, its
  peak since the last line, every subsystem (`architecture.md`, "Memory") and each
  subsystem's own peak since the last line (`peak_<subsystem>`, each at its own moment).
  `OPENSH_BENCH_PHASES=1` adds a line at every `bench-load` mark (`at <mark>`), so each
  load phase gets its own peaks (the load's whole peak is then the largest of them).

`OPENSH_VFS_TRACE=<part of a path>` prints the call stack of every read of a matching
file (with `--bench`; the release build's `.pdb` names the functions): how the rereads
below were attributed.

`tools/load_bench.py` runs the scenarios on stock, OAE and GWX and prints one table per
scenario, the median and half the range of the runs per set (`tools/README.md`):

| Scenario | Steps |
|---|---|
| `menu` | start-up to the main menu, 60 menu frames |
| `mission` | the menus' first single mission: load, play, save, menu, load the save, play, menu |
| `career` | a new career's first patrol from the menus: the same steps |
| `cycles` | the first single mission loaded and left five times (leaks) |
| `stream` | a campaign patrol at time compression with `--perf-log` (streaming hitches and their stage) |

```
python tools/load_bench.py --exe F:/build/x/release/opensh.exe --scenarios mission --sets oae --runs 3
python tools/load_bench.py --exes base.exe,new.exe --scenarios career --runs 2   # A/B, interleaved
```

Build with `--features memtrack` for the heap columns. The runner sets `OPENSH_QUIET=1`
(an invisible window, sound to the null output; the mixer and its `bench-audio` cost still
run). Every run holds the machine's
benchmark lock (`instructions/test-speed.md`); A/B binaries run interleaved (A B A B…).
The file cache is warm after a set's first run (Windows offers no unprivileged way to drop
it), so all numbers are warm-cache numbers; window 1280×720, release, RTX 4090 / Vulkan,
16 threads, a 120 Hz display (play frames sit at 8.3 ms: vsync).

## Files

| File | Covers | Read when |
|---|---|---|
| `baseline.md` | Setup, baseline numbers and their reading. | comparing load times against the baseline. |
| `changes.md` | Each round of load work: shared library, HUD on a worker, units' files, shared geometry. | changing what loads read or keep. |
| `findings.md` | Ranked findings and open proposals. | choosing the next load-time work. |
