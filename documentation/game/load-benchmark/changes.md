# Game: load benchmark, changes

Baseline: `baseline.md`; the benchmark: `README.md`.

## Shared library work and split loading steps

A = the code before (the per-user library scans, a folder walk per `Vfs::new`, the rooms
one after another, the HUD upload, the deck crews and most of `Game::new` in one
main-thread step each), B = after (`game/loading.md`: `Vfs::shared`, `opensh_assets::shared`,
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

## The HUD on a worker, the heap peak, the library rereads

A = the code before (with the accounting below), B = after (`game/loading.md`): the original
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

## The units' files and the library read once, the HUD streamed

A = the code before, B = after (`game/loading.md`): each unit class's `.dat`, `.zon`, `.val`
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

## Light unit files, a patrol's classes read ahead

A = the code before, B = after: the units' files the readers share from the scenario's
read to "game made" are parsed light (`opensh_assets::shared::light`: nodes, names,
controllers and the meshes' bounds; no geometry or embedded textures; the model build
parses its own), and a campaign patrol reads the classes it may spawn on a worker
(`game/threads.md`, "Data on the simulation thread"; `sim_reads` 0 in every B run).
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

## Shared unit geometry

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

The convoy mission (`rendering/frame-survey.md`, A (4)): 1314 → 1202, 1164 → 1028, 1253 → 1085
meshes. The meshes saved are small (fittings), so the slabs' GPU memory and the load's
times and peaks stay within their spread; the content hash runs on the model workers.
