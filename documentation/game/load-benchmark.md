# Game: the load benchmark

What the player waits for outside the rendered frame and the simulation tick: start-up to
the main menu, loading a mission, a career patrol or a save, going back to the menu,
saving; the data read for it, the memory it leaves, the loading screen's stalls. How it is
measured, the baseline and what was found. The frame itself: `rendering/frame-cost.md`;
the tick: `simulation/core.md`, "Performance"; the loading steps: `loading.md`.

## The benchmark

`--bench "<steps>"` (window only) carries out steps separated by `|`, one per redraw, and
prints `bench-…` lines on stdout:

| Step | Does |
|---|---|
| `launch:<menu script>` | from the main menu, the menu script's launch (`front-end.md`, "Front end"), then waits until playable |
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
  lists the files read most often again. Load-independent: use it for decisions.
- `bench-mem <label>`: private bytes, GPU memory, and in a `memtrack` build the heap, its
  peak since the last line and every subsystem (`architecture.md`, "Memory").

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

## Baseline and changes

A = the code before this work, B = after; median ± half the range of 2–3 interleaved runs
under the lock (career and cycles: 2 runs; the machine was still shared, so a ±10–30 %
spread on wall times is normal; the data read, sizes and memory are exact).

Start-up to the main menu (`menu`, ms from the process start; the menu's first frame):

| | stock | OAE | GWX |
|---|---|---|---|
| data open (folder walk) | 46–76 | 46–72 | 75–102 |
| settings read | 63–139 | 63–136 | 105–181 |
| sound open | 198–274 | 168–242 | 269–360 |
| cloud map (worker, beside the sound) | 126–255 | 149–163 | 528–578 |
| renderer ready (adapter, pipelines) | 549–636 | 533–616 | 655–753 |
| menu shown | 940–1020 | 940–1045 | 1135–1260 |

A single mission from the menus (`mission`; the first single mission, 12 units; ms from
the launch; A → B):

| | stock | OAE | GWX |
|---|---|---|---|
| scenario read (worker) | 198 → 190 | 694 → 611 | 718 → 676 |
| game made (`Game::new`, main thread) | 142 → 141 | 179 → 179 | 230 → 232 |
| models in | 586 → 547 | 2091 → 1878 | 2299 → 2560 (±300) |
| stations in | 916 → 879 | 2394 → 2298 | 2527 → 2787 (±500) |
| playable | 995 → 949 | 2463 → 2377 | 2614 → 2866 (±520) |
| longest loading-screen frame | 143 | 270 | 270–375 |
| data read in the load | 966 → 835 MB | 6.0 → 5.3 GB | 3.5 → 2.9 GB |
| of it read again | 676 → 546 MB | 4.1 → 3.4 GB | 2.6 → 2.0 GB |
| save: time / size | 31 → 27 ms / 371 → 294 KB | 19 → 26 ms / 327 → 251 KB | 35 → 26 ms / 384 → 279 KB |
| Exit To Menu: leave the game / menu shown | 50 / 62 | 85 / 125 | 80–115 / 125–170 |
| save loaded: playable | 999 → 915 | 2128 → 2818 (±930) | 2369 → 2637 (±350) |

The single mission's wall times are within the spread; its data read fell 12–18 %. The
animation clips and state graphs then became one index per data set (B → B2, three
interleaved runs): data read 824 → 606 / 5292 → 4670 / 2916 → 2709 MB (stock / OAE /
GWX), playable 897 → 846 / 2040 → 1776 / 2284 → 2184 ms; A → B2 the single mission reads
22–37 % less.

A career's first patrol from the menus (`career`; stock about 60 units, the mod packs
about 120):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read (worker) | 613 → 943 (±340) | 4249 → 3132 | 4814 → 2147 |
| playable | 1580 → 2741 (±965) | 6750 → 7122 (±1170) | 7489 → 4492 |
| data read in the load | 1.2 GB → 0.8 GB | 13.6 → 6.5 GB | 12.9 → 7.3 GB |
| of it read again | 876 → 494 MB | 11.7 → 4.6 GB | 10.3 → 4.7 GB |
| save: time (main thread) | 35 → 20 ms | 1310 → 85 ms | 1016 → 179 ms |
| save: size | 315 → 231 KB | 11.3 → 1.7 MB | 15.3 → 2.0 MB |
| save file read (main thread, the loading screen frozen) | 31 → 11 ms | 74 s → 0.18 s | 106 s → 0.27 s |
| save loaded: playable | 2.5 → 4.3 s (±2.8) | 85.7 → 4.8 s | 176 → 5.2 s |
| save loaded: data read | 688 → 589 MB | 12.0 → 4.2 GB | 10.8 → 4.2 GB |

(The stock career's B runs overlapped another agent's load; its data read, the exact
measure, fell.)

Five load → menu cycles of the first single mission (`cycles`), A and B alike: after
the first cycle the menu holds private 1.0 / 1.45 / 1.5–1.7 GB (stock / OAE / GWX), GPU
291–295 / 623–627 / 592–600 MB and heap 78.7 / 110–112 / 201–203 MB, and each load ends
at heap 320 / 393 / 366 MB, the same in cycles 2–5: no leak. What stays between missions
by design: the original HUD's pages on the GPU (`loading.md`, about 150 / 450 / 420 MB
with their fonts), the sound's decoded effects (heap `sound` 9 → 41 MB in OAE after the
first mission), the land data. Each load reads the same megabytes again (679 / 4369 /
3477 MB before, 536 / 3314 / 2561 after): nothing that survives a mission saves a read
of the next.

Sound: the device callback (mixing a mission's 3D sounds, the interior ambience and the
music) took 0.2–0.4 % of a core during play in every set and 0.1 % in the menus
(`bench-audio`); no main-thread audio stage above 0.1 ms was seen. The window's HUD,
map and TDC per-frame cost is in `rendering/frame-cost.md` and `performance-overlay.md`
(per-stage CSV); in these loads the play frames held 8.3 ms (vsync) with a p99 of
8.6–11.6 ms.

## Ranked findings

Cost × how often, largest first. "Loaded machine" marks numbers taken before the
benchmark lock, while other agents' builds and runs shared the machine (order of
magnitude only).

| # | Where | Cost | How often | State |
|---|---|---|---|---|
| 1 | Loading a career save: the repeated-key check of an INI section was quadratic, and the sensor track tables wrote every cell (331 000 keys in one section) | 74 s (OAE) / 106 s (GWX) on the main thread, the loading screen frozen; 11–15 MB files; saving 1.0–1.3 s | every career save and load in the mod packs | fixed: 0.18 / 0.27 s, 1.7 / 2.0 MB, save 85 / 179 ms |
| 2 | Library files parsed again per unit or model: the ASW library per group spawned (118 times in a career load), the sensor library's radar sets per model, the unit library index per model cache, the clip and state-graph indexes per cache | career load reads 13.6 GB (OAE), 11.7 GB of it again | every load | fixed: career 6.5 GB; single mission −22–37 % |
| 3 | Library files still scanned per user: the gun, ASW, air and electronics libraries, the harbour kit, the debris men each read the whole library `.dat` set (315 MB OAE, 295 MB GWX, 64 MB stock per scan); scenes over the 24 MB scene-cache cap parsed again per model | 3.3 GB read again per OAE single mission, 1.6–2.0 GB GWX, 0.3 GB stock | every load | proposal 1, 2 |
| 4 | Station rooms built one after another on one worker (Command 319, Radio 117, Conning 94 ms; loaded machine) then uploaded | stations in − models in: 240–400 ms per load | every load | proposal 4 |
| 5 | The data folders walked again per `Vfs::new` (sim, sound, campaign, workers) | 5–7 walks per mission load, 12 per career; ~45 ms each on the mod packs | every load | proposal 3 |
| 6 | Main-thread steps of the loading screen: the HUD upload 125–200 ms, the deck crews 93–193 ms, `Game::new` 140–230 ms (land 66–92, map 20–50, recognition 9–30, weather 25) | longest loading frame 140 / 190–250 / 210–245 ms | every load | proposal 5 |
| 7 | Start-up: renderer ready 0.55–0.75 s; the cloud map 0.53–0.58 s on a worker in GWX; the first renderer of a boot 2.8 s once (driver cache; loaded machine) | menu at 0.94–1.26 s | every start | measured; nothing to fix cheaply |
| 8 | The menu's museum preload | about 0.9 GB read (OAE) | each visit to the museum | proposal 6 |
| 9 | Sound | 0.2–0.4 % of a core | always | nothing to do |
| 10 | Exit To Menu | 40–165 ms | each return | nothing to do |

Memory: no growth over five load → menu cycles (heap and private flat after the first);
the GPU's spare HUD pages and the decoded sounds stay by design (`loading.md`).

## Proposals (not done)

1. **One library pass per data set.** Read the units' library `.dat` set once per data
   set into a shared index (name → node and its parsed scene), used by the gun, ASW,
   air and electronics libraries, the harbour kit and the debris men. Saves the
   remaining 1.6–3.3 GB of rereads per mod-pack mission (about 0.3–0.6 s of parsing
   across the workers).
2. **Share parsed library scenes across caches.** The forked and worker `AssetCache`s
   each parse the large library scenes again (the materials sequence, 62 MB, 5–15 times
   per load; an engine animation file, 34 MB, 9–13 times) because they exceed the
   24 MB scene cap; an `Arc` cache of parsed scenes per data set keyed by path would end
   it.
3. **Clone the data index instead of walking again.** `Vfs::new` walks the folders on
   every call (5–7 per mission, 12 per career: 0.25–0.6 s of CPU on the mod packs); an
   `Arc` of the built index per root list makes the later ones free.
4. **Build the station rooms in parallel.** The rooms are independent; building them on
   the worker pool would cut the stations step from about 730 ms to about the longest
   room (Command, about 320 ms; loaded machine).
5. **Split the main-thread loading steps.** The HUD upload and the deck crews in steps
   of at most ~30 ms, and the recognition manual, the map and the land open of
   `Game::new` on workers: the longest loading frame from 190–250 ms to about 50 ms in
   the mod packs (no change in the total).
6. **The museum's preload** reads about 0.9 GB in OAE on entering; it could share the
   mission's unit library pass (proposal 1).
