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
  lists the files read most often again; `sim_reads`, the reads on the simulation thread
  since the start (`threads.md`, "Data on the simulation thread": 0). Load-independent:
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

### Shared library work and split loading steps

A = the code before (the per-user library scans, a folder walk per `Vfs::new`, the rooms
one after another, the HUD upload, the deck crews and most of `Game::new` in one
main-thread step each), B = after (`loading.md`: `Vfs::shared`, `opensh_assets::shared`,
`LibraryIndex::nodes_named`, the prelude, the budgeted preload steps, the rooms side by
side). Interleaved A B A B under the lock, warm cache; median ± half the range of 3 runs
(mission), 2 (career), 1 (cycles, menu).

The first single mission from the menus (ms from the launch; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read | 211 (±261) → 97 | 625 (±968) → 380 | 694 → 405 |
| game made | 439 → 276 | 899 (±1450) → 618 | 992 → 622 |
| `Game::new` on the main thread | 142 → 38 | 179 → 49 | 230 → 54 |
| models in | 629 (±402) → 361 | 1740 (±2062) → 1331 | 2192 → 1777 |
| stations in − models in | 426 → 152 | 374 → 171 | 197 → 145 |
| playable | 1144 (±684) → 603 | 2204 (±2456) → 1602 | 2470 → 2023 |
| save loaded: playable | 1058 → 620 | 3665 (±2727) → 1463 | 2412 (±644) → 1853 |
| longest loading-screen frame | 222 → 59 | 272 → 110 | 291 → 130 |
| loading frames over 100 ms | 3 → 0 | 6 → 2 | 5 → 1 |
| longest main-thread step | deck crews 96 | deck crews 162 | deck crews 125 |
| ↳ after | rooms upload step 33 | HUD upload step 44 | HUD upload step 44 |
| folder walks in the load | 8 → 0 | 7 → 0 | 6 → 0 |
| data read, menu and load | 651 → 565 | 4807 → 3292 | 2941 → 2029 |
| of it read again (load) | 353 → 188 | 2929 → 1203 | 2066 → 934 |
| heap after the load | 314 → 270 | 356 → 322 | 361 → 321 |
| heap peak in the load | 421 → 549 | 1290 → 1400 | 912 → 1412 |

The museum's preload, which runs in the menu, now finishes before the launch: 0.56–0.79 s →
0.45–0.50 s in OAE (1.2–2.8 s when a load started beside it), 0.56–0.64 → 0.51–0.56 s
in GWX, about 0.2 s either way in stock. For that reason the table counts the menu's
reads together with the load's. The longest loading frame left in the mod packs is the
original HUD's load (78–123 ms, once per run), not a mission step. Every
mission step stays at or under its budget: `Game::new` 38–54 ms, the upload steps
31–45 ms.

A career's first patrol (ms; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read | 863 → 741 | 4019 (±1690) → 2118 | 2130 → 2078 |
| playable | 2133 → 1490 | 6840 (±2018) → 3978 | 4672 → 4343 (±394) |
| save loaded: playable | 2225 → 1394 | 4672 → 3055 | 4925 → 4299 |
| longest loading-screen frame | 295 → 60 | 361 → 100 | 303 → 160 |
| folder walks | 13 → 0 | 10–11 → 0 | 12 → 0 |
| data read / of it again | 801 / 477 → 657 / 337 | 5636 / 3732 → 4367 / 2462 | 6887 / 4299 → 5624 / 3036 |
| heap after / peak | 368 / 437 → 317 / 484 | 427 / 1198 → 385 / 1334 | 506 / 1636 → 438 / 1836 |
| save: capture + compose + write | 18 → 17 ms | 115 → 116 ms | 130 → 121 ms |

Memory by subsystem after the load (MB, mission; the same after 300 frames of play):
models 115 → 108 / 133 → 126 / 119 → 119 (stock / OAE / GWX), hud 13.8 → 6.4 / 13.6 →
7.3 / 15.4 → 7.1, sound 11.7 → 4.3 / 8.7 → 2.5 / 12.5 → 4.3, harbours 7.4 → 0 / 6.3 → 0
/ 8.2 → 0, other 34.6 → 20.3 / 34.3 → 22.7 / 42.3 → 25.3; textures, land tiles, map,
terrain, sea, anim and render are unchanged. Most of the drop is the data folders' index,
which several subsystems each built (about 7 MB each) and which is now one. The higher
peak during the load is the price of sharing. The libraries and large scenes stay for
the whole load (`opensh_assets::shared::hold`), and the rooms build side by side, each
with its textures decoded at once.

Five load → menu cycles (`cycles`, B): the heap after each load is 270.0 / 273.2–273.6 MB
(stock), 321.7 / 355.5–356.1 (OAE), 320.3 / 321.8–322.5 (GWX), and the menu's heap
68–75 / 84–136 / 204–232 MB. It moves with the museum's preload in the menu, which now
finishes there (scenes 0–24 MB), and does not grow: nothing leaks from load to load. The
GPU in the menu stays at 292 / 624–632 / 608 MB.

### The HUD on a worker, the heap peak, the library rereads

A = the code before (with the accounting below), B = after (`loading.md`): the original
HUD loads on a worker from the load's start; the station HUD's textures decode once the
unit models are in; the load's hold of the shared data ends when no worker reads it
(`Game::load_reads_done`) instead of at land in, and keeps only what was made or found
while it lived; the rooms build two at a time; the library index's scan parses the large
library files for itself instead of through the shared cache (where the hold kept them);
the embedded-texture index scans 160 MB of files at a time; the readers that parsed a
library file themselves (the visual sensors' config, the decoys and electronic sets, the
anti-submarine library's files, the hazard libraries) go through
`opensh_assets::shared::scene`; the museum's preload holds the shared data while it loads.
Both builds were measured with the accounting of B: the station HUD's decoded textures
count as `hud` (decoded on threads of their own, they counted as "other") and every
subsystem's peak is printed. Interleaved
A B A B under the lock, warm cache; median ± half the range of 3 runs (mission), 2
(career), 1 (cycles, menu).

The first single mission from the menus (ms from the launch; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| HUD load (B: on a worker) | 43 on the main thread → 56 | 91 → 82 | 100 → 111 |
| models in | 323 → 313 | 1276 → 1104 | 1608 → 1534 |
| stations in | 460 → 507 | 1393 → 1562 | 1720 → 1921 |
| playable | 537 → 577 (±26) | 1482 (±67) → 1632 | 1809 → 1992 |
| longest loading-screen frame | 48 → 63 (±11) | 113 → 112 (±14) | 123 (±20) → 98 |
| loading frames over 100 ms | 0 → 0 | 2 → 1 | 2 → 0 |
| data read / of it again | 452 / 181 → 412 / 145 | 3058 / 1191 → 2993 / 1125 | 1767 / 934 → 1733 / 900 |
| heap after the load | 270 → 270 | 322 → 322 | 321 → 321 |
| heap peak in the load | 564 → 562 | 1414 → 1235 (±60) | 1436 → 1021 |
| ↳ peak of models / HUD / scenes / textures | 264 / 97 / 129 / 79 → 265 / 100 / 132 / 79 | 464 / 461 / 406 / 212 → 451 / 461 / 357 / 212 | 400 / 422 / 409 / 219 → 400 / 425 / 348 / 219 |
| save loaded: playable | 552 → 559 | 1490 → 1458 | 1845 → 1885 |
| save loaded: read again | 133 → 104 | 512 → 447 | 694 → 660 |
| save loaded: heap peak | 489 → 486 | 925 → 974 | 952 → 976 |

Where the peak is (`OPENSH_BENCH_PHASES=1`, OAE, one run): in A all of it falls between
"game made" and "models in" (1415 MB: models 444, the station HUD's textures 466, scenes
396, textures 212); in B the models' phase peaks at 1016 MB and the HUD's decode, after
it, at 1260 MB (the shared scenes, 330 MB, still held until the rooms and crews are
built); GWX 981 / 1021 MB. The HUD's textures are decoded only by the first mission of a
run (later ones keep the HUD), so the save loaded, without them, peaks where it did
(+25–50 MB in the mod packs: the library files the readers now share stay held for the
load). The price of the lower peak is the first mission's stations: the HUD's textures
decode and upload after the models instead of beside them (+150–200 ms to playable in
the mod packs, +40 ms stock); the models are in 70–170 ms sooner. The original HUD's load
left the main thread (78–123 ms there before): the longest loading frame left is a
budgeted upload step or `Game::new` plus a GPU-bound present (95–123 ms in OAE).

A career's first patrol (ms; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read | 553 → 504 | 1730 (±94) → 1620 | 1885 (±141) → 1789 |
| models in | 815 → 740 | 2549 (±101) → 2436 | 3049 (±138) → 2817 |
| playable | 1236 → 1173 | 3529 (±138) → 3656 | 4165 (±238) → 4059 |
| longest loading-screen frame | 63 → 48 | 119 → 110 | 230 → 156 (±36) |
| data read / of it again | 625 / 285 → 588 / 258 | 4343 / 2434 → 4084 / 2175 | 5667 / 3075 → 5370 / 2777 |
| heap peak | 484 → 528 | 1379 → 977 | 1901 → 1651 |
| save loaded: playable | 1216 → 1172 | 2871 → 2888 | 3744 → 3739 |
| save loaded: read again / heap peak | 171 / 488 → 163 / 470 | 919 / 983 → 877 / 1020 | 1516 / 1603 → 1478 / 1627 |

The menus to 500 idle frames (start-up and the museum's preload, finished; 2 runs): data
read 292 → 265 / 1342 → 1161 / 3803 → 3548 MB (stock / OAE / GWX), of it again 99 → 77 /
734 → 560 / 1176 → 866 MB; the heap after it 73.6 / 143.6 / 174.4 MB, the same in A and
B: the museum's hold keeps nothing once its preload is done.

Five load → menu cycles (`cycles`, B): the heap after each load is 270.3 / 273.6–274.0 MB
(stock), 322.3 / 355.8–356.4 (OAE), 320.9 / 322.1–322.8 (GWX): flat, nothing leaks. The
menu's heap (73–78 / 145–153 / 247–251 MB, A 69–77 / 133–137 / 229–235) is read while the
museum's preload still runs and holds its shared data; the GPU in the menu stays at
305 / 637 / 621 MB.

### The units' files and the library read once, the HUD streamed

A = the code before, B = after (`loading.md`): each unit class's `.dat`, `.zon`, `.val`
and `.sim` parsed once for the scenario's readers (guns, fire zones, keel, armour and
collision hulls) and the prelude's (wash strips, spray) through
`opensh_assets::shared::unit_scene`, kept by the load's hold until the game is made
(`Hold::let_units_go`; the model build reads its own: kept through the model build they
added 45–60 MB to the GWX peak); one read of the library for the gun, ASW, air,
electronics and state-graph readers (`opensh_assets::library_scan`: which library files
hold which controller classes; a reader reads only those); the station HUD's textures
decoded beside the models on four threads in parts of about 8 MB, a part freed once on
the GPU (`ui/gpu-backend.md`). Interleaved A B A B under the lock, warm cache; median ±
half the range of 3 runs (mission), 2 (career), 1 (cycles).

The first single mission from the menus (ms from the launch; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read | 80 → 64 | 358 → 297 | 441 → 286 |
| models in | 305 → 306 | 1100 → 1088 | 1576 → 1467 |
| stations in | 490 → 500 | 1607 → 1456 | 1949 → 1592 |
| playable | 559 → 579 (±16) | 1677 → 1527 | 2020 → 1663 |
| longest loading-screen frame | 53 → 52 | 99 → 107 | 112 (±29) → 100 |
| data read in the load / of it again | 462 / 195 → 343 / 73 | 3092 / 1224 → 2637 / 770 | 2002 / 1168 → 1208 / 374 |
| heap peak in the load | 566 → 510 | 1252 → 1047 | 1028 → 1031 |
| ↳ peak of HUD / scenes | 100 / 131 → 27 / 139 | 466 / 361 → 71 / 388 | 425 / 348 → 84 / 483 |
| save loaded: playable | 556 → 548 | 1490 → 1413 | 1911 → 1730 |
| save loaded: data read / of it again | 396 / 175 → 224 / 47 | 1080 / 537 → 715 / 209 | 1626 / 934 → 915 / 244 |
| save loaded: heap peak | 498 → 493 | 968 → 959 | 983 → 983 |

By item (the data read is exact; B1 = the units' files alone, measured beside A): the
units' files cut the load's read again by 125 / 210 / 620 MB (stock / OAE / GWX; a ship's
`.dat` was read 9–13 times, now once by the readers and once by the model build); the
library's one read cut another 40 / 240 / 300 MB. The HUD's stream moved the first
mission's stations 150 / 360 ms sooner (OAE / GWX; stock, whose HUD is small, is the
same) and its decoded textures on the heap from 420–466 MB to 70–85 MB at a time.

A career's first patrol (ms; MB):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| scenario read | 520 → 473 | 1663 → 1306 | 1870 → 1340 |
| models in | 758 → 713 | 2473 → 2102 | 2856 → 2409 |
| playable | 1186 → 1163 | 3753 → 3139 | 4047 → 3424 |
| data read / of it again | 659 / 328 → 502 / 171 | 4319 / 2409 → 3445 / 1535 | 5689 / 3096 → 4281 / 1689 |
| heap peak | 537 → 489 | 983 → 1019 | 1657 → 1641 |
| ↳ peak of HUD / scenes | 97 / 128 → 30 / 149 | 455 / 306 → 71 / 341 | 411 / 429 → 84 / 515 |
| save loaded: playable | 1165 → 1108 | 2835 → 2687 | 3887 → 3573 |
| save loaded: data read again | 226 → 62 | 1065 → 347 | 1933 → 784 |

A cap on the models built ahead of their upload (the workers took no new job while more
than 128 MB of prepared uploads waited) was measured and left out: in a single mission
it never acts (6 models on 6 threads; 121 MB waited at most), and in a career (15
threads, 300–390 MB waiting at most) it raised the peak (OAE 1019 → 1092, GWX 1641 →
1848 MB) and did not make the load faster: the waiting workers' caches stay alive while
they wait.

Saves are the same (only the write time and the wall-clock-driven sound cue timer
differ, as between two A runs). Five load → menu cycles (`cycles`, B): the heap after
each load is 276.1 / 279.5 MB (stock), 328.3 / 361.8–362.6 (OAE), 327.3 / 328.6–329.2
(GWX), flat as before: nothing leaks.

### Light unit files, a patrol's classes read ahead

A = the code before, B = after: the units' files the readers share from the scenario's
read to "game made" are parsed light (`opensh_assets::shared::light`: nodes, names,
controllers and the meshes' bounds; no geometry or embedded textures; the model build
parses its own), and a campaign patrol reads the classes it may spawn on a worker
(`threads.md`, "Data on the simulation thread"; `sim_reads` 0 in every B run).
Interleaved A B A B under the lock, warm cache; median of 2 runs (ms, MB; first load /
the save loaded):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| mission: scenes peak | 135 → 127 / 133 → 126 | 388 → 370 / 354 → 340 | 476 → 400 / 468 → 362 |
| mission: heap peak | 510 → 512 / 499 → 503 | 1038 → 1058 / 959 → 985 (±21) | 1051 → 1054 / 999 → 983 |
| mission: read again | 66 → 69 / 40 → 40 | 959 → 856 (±86) / 209 → 164 (±46) | 388 → 365 / 245 → 245 |
| mission: playable | 617 → 578 / 557 → 647 (±62) | 1740 → 3749 (one run of 5.8 s) / 1591 → 1439 | 2226 → 1835 / 2212 → 2142 |
| career: scenes peak | 147 → 128 / 156 → 129 | 340 → 304 / 351 → 307 | 512 → 406 / 566 → 378 |
| career: heap peak | 491 → 486 / 475 → 477 | 1019 → 1018 / 1028 → 1032 | 1664 → 1684 / 1680 → 1639 |
| career: data read / of it again | 523 / 191 → 526 / 183 | 3495 / 1586 → 3585 / 1676 | 4292 / 1699 → 4333 / 1740 |
| career: playable | 1135 → 1161 / 1136 → 1109 | 3201 → 3253 / 2759 → 2751 | 3511 → 3440 / 3698 → 3664 |
| career: heap after 300 frames | 416 → 416 | 531 → 535 | 682 → 687 |

The scenes' peak fell 8–106 MB with nothing read again; the heap's peak is set at
another moment (the models' build, the HUD's textures), so it stays. The career load
reads 40–90 MB more (the read-ahead: every class's `.cfg`, the first classes' files)
and the patrol holds 4–5 MB more. Wall times are within the spread. Saves and a
four-hour headless patrol's state (stock, GWX) are the same in A and B.

### Shared unit geometry

A = the code before, B = the units' equal meshes converted once and equal meshes of
different scenes uploaded once (`rendering/frame.md`, "Shared geometry"). `mission`
scenario, release `memtrack` builds, interleaved A B A B under the lock, warm cache,
median of 2 runs (ms, MB; the machine busy, OAE's B runs disturbed from the start-up on):

| | stock A → B | OAE A → B | GWX A → B |
|---|---|---|---|
| meshes on the GPU after the load (`bench-meshes`) | 775 → 754 (46.4 → 46.1 MB) | 1090 → 914 (94.8 → 85.8 MB) | 771 → 747 (69.4 → 65.0 MB) |
| GPU memory after the load (wgpu) | 439 → 440 | 1042 → 1043 | 1039 → 1030 |
| heap peak | 506 → 518 | 1046 → 1016 | 1038 → 1049 |
| playable | 582 → 595 | 1925 → 2478 (±296 / ±227) | 1952 → 1868 |

The convoy mission (`frame-survey.md`, A (4)): 1314 → 1202, 1164 → 1028, 1253 → 1085
meshes. The meshes saved are small (fittings), so the slabs' GPU memory and the load's
times and peaks stay within their spread; the content hash runs on the model workers.

## Ranked findings

Cost × how often, largest first. "Loaded machine" marks numbers taken before the
benchmark lock, while other agents' builds and runs shared the machine (order of
magnitude only).

| # | Where | Cost | How often | State |
|---|---|---|---|---|
| 1 | Loading a career save: the repeated-key check of an INI section was quadratic, and the sensor track tables wrote every cell (331 000 keys in one section) | 74 s (OAE) / 106 s (GWX) on the main thread, the loading screen frozen; 11–15 MB files; saving 1.0–1.3 s | every career save and load in the mod packs | fixed: 0.18 / 0.27 s, 1.7 / 2.0 MB, save 85 / 179 ms |
| 2 | Library files parsed again per unit or model: the ASW library per group spawned (118 times in a career load), the sensor library's radar sets per model, the unit library index per model cache, the clip and state-graph indexes per cache | career load reads 13.6 GB (OAE), 11.7 GB of it again | every load | fixed: career 6.5 GB; single mission −22–37 % |
| 3 | Library files still scanned per user: the gun, ASW, air and electronics libraries, the harbour kit, the debris men each read the whole library `.dat` set (315 MB OAE, 295 MB GWX, 64 MB stock per scan); scenes over the 24 MB scene-cache cap parsed again per model | 3.3 GB read again per OAE single mission, 1.6–2.0 GB GWX, 0.3 GB stock | every load | fixed: one library index and one of each library per data set, large scenes shared; read again 2.9 → 1.2 GB (OAE), 2.1 → 0.9 GB (GWX), 0.35 → 0.19 GB (stock); then one library read for every class-finding reader and each unit's files parsed once: 1.22 → 0.77 GB (OAE), 1.17 → 0.37 GB (GWX), 0.20 → 0.07 GB (stock) |
| 4 | Station rooms built one after another on one worker (Command 319, Radio 117, Conning 94 ms; loaded machine) then uploaded | stations in − models in: 240–400 ms per load | every load | fixed: rooms side by side, started with the prelude; 145–171 ms |
| 5 | The data folders walked again per `Vfs::new` (sim, sound, campaign, workers) | 5–7 walks per mission load, 12 per career; ~45 ms each on the mod packs | every load | fixed: `Vfs::shared`, 0 walks in a load |
| 6 | Main-thread steps of the loading screen: the HUD upload 125–200 ms, the deck crews 93–193 ms, `Game::new` 140–230 ms (land 66–92, map 20–50, recognition 9–30, weather 25), the original HUD's load 78–123 ms (once per run) | longest loading frame 140 / 190–250 / 210–245 ms | every load | fixed: steps of at most the budget (31–60 ms), the original HUD on a worker; longest frame 63 / 95–123 / 98 ms (an upload step or `Game::new` and a GPU-bound present) |
| 7 | Start-up: renderer ready 0.55–0.75 s; the cloud map 0.53–0.58 s on a worker in GWX; the first renderer of a boot 2.8 s once (driver cache; loaded machine) | menu at 0.94–1.26 s | every start | measured; nothing to fix cheaply |
| 8 | The menu's museum preload | about 0.9 GB read (OAE) | each visit to the museum | shares the library work: 0.56–0.79 → 0.45–0.50 s (OAE); holds the shared data while it loads: menus read again 734 → 560 MB (OAE), 1176 → 866 MB (GWX) |
| 11 | The load's heap peak: the station HUD's textures (420–466 MB decoded in the mod packs' first mission), the unit models' build (400–464 MB), the shared scenes held for the load (350–410 MB) and the textures (210 MB) at the same moment | peak 1.4 GB (OAE, GWX) | the first mission of a run (the HUD); every load (the rest) | cut: the hold ends earlier and keeps less, the HUD's textures stream (decoded beside the models a part at a time, each freed once uploaded); 1414 → 1047 MB (OAE), 1436 → 1031 MB (GWX), and the first mission's stations in as soon as before the cut |
| 9 | Sound | 0.2–0.4 % of a core | always | nothing to do |
| 10 | Exit To Menu | 40–165 ms | each return | nothing to do |

Memory: no growth over five load → menu cycles (heap and private flat after the first);
the GPU's spare HUD pages and the decoded sounds stay by design (`loading.md`).

## Proposals (not done)

1. **The model build's peak**: the unit models' builds (400–450 MB) and their textures
   (210 MB) are now the largest part of the load's peak; fewer builds at once would lower
   it at the cost of the models' time (a cap on the uploads waiting did not help, above).
