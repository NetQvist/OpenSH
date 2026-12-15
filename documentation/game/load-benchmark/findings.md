# Game: load benchmark, findings and proposals

The benchmark: `README.md`; baseline `baseline.md`; changes `changes.md`.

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
the GPU's spare HUD pages and the decoded sounds stay by design (`game/loading.md`).

## Proposals (not done)

1. **The model build's peak**: the unit models' builds (400–450 MB) and their textures
   (210 MB) are now the largest part of the load's peak; fewer builds at once would lower
   it at the cost of the models' time (a cap on the uploads waiting did not help, above).
