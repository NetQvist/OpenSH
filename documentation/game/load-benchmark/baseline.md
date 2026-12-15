# Game: load benchmark, baseline

The benchmark and its steps: `README.md`.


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
by design: the original HUD's pages on the GPU (`game/loading.md`, about 150 / 450 / 420 MB
with their fonts), the sound's decoded effects (heap `sound` 9 → 41 MB in OAE after the
first mission), the land data. Each load reads the same megabytes again (679 / 4369 /
3477 MB before, 536 / 3314 / 2561 after): nothing that survives a mission saves a read
of the next.

Sound: the device callback (mixing a mission's 3D sounds, the interior ambience and the
music) took 0.2–0.4 % of a core during play in every set and 0.1 % in the menus
(`bench-audio`); no main-thread audio stage above 0.1 ms was seen. The window's HUD,
map and TDC per-frame cost is in `rendering/frame-cost.md` and `game/performance-overlay.md`
(per-stage CSV); in these loads the play frames held 8.3 ms (vsync) with a p99 of
8.6–11.6 ms.
