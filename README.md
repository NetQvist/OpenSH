# OpenSH

An open-source Second World War submarine game engine, written in Rust with wgpu (Vulkan
first). OpenSH contains **no game content**: you need a legitimate copy of the game data and
point the engine at its data folder.

Supported data sets (goal): the stock data and the "OAE" and "GWX" mod packs. Stock comes first.

- Build: `documentation/building.md` · Status: `documentation/status.md`
- Contributors (human or AI): read `CLAUDE.md` first.

## Build and run

Requirements: stable Rust 1.95 or newer, a Vulkan-capable GPU and driver, and Python 3 (for the
repo tools). On Linux you also need the ALSA development package (`libasound2-dev` or
`alsa-lib-devel`).

```
cd src
cargo build --release
cargo run --release -p opensh -- --data <path to your data folder>
```

Point `--data` (or the `OPENSH_DATA` variable) at the root of your own legitimate copy of the
data. Mod packs go on top with `--mod <dir>` (repeatable). The full list of options and
environment variables is in `documentation/building.md`.

To run the tests: `python tools/test.py quick <crate>` (see `documentation/building.md`, "Tests").

## Debug mode and overlays

The unit debug views and the weather panel are off by default. Start the game with `--debug`
(or set `[Debug] Enabled=1` in the settings file) to allow them, so players cannot switch them
on by accident. The other overlays below work without it.

| Key | Overlay | Needs `--debug` |
|-----|---------|-----------------|
| Ctrl+F9 | Debug panel of weather and time. While it is open: `W` wind, `H` wind heading, `C` clouds, `P` precipitation, `F` fog, `N` natural weather, `M`/`T` clock, `D`/`O` date, `1`–`4` sun events, `G` type a time, Ctrl+F9 or Esc closes it | yes |
| Ctrl+F10 | Unit labels: off, compact, detailed (every unit's state over it in the 3D views) | yes |
| Ctrl+Shift+F10 | Unit list: one line per unit, nearest first | yes |
| Ctrl+Shift+F9 | Map reveal: every unit on the navigation and attack maps | yes |
| Shift+F12 | Debug marker poles over torpedoes and dived boats (also `--markers`) | no |
| Ctrl+Shift+F12 | Performance overlay: frame cost (also `--perf-overlay`) | no |
| Ctrl+F8 | Show the frame rate | no |

Headless runs take the same views as flags: `--unit-labels`, `--unit-list`, `--map-reveal`,
`--unit-range-km`, `--markers`, `--perf-overlay`, `--perf-log <file.csv>` (per-frame timings).

Details: `documentation/game/debug.md`, `debug-panel.md`, `performance-overlay.md`,
`running.md` (options) and `controls-stations.md` (all keys).

License: GPL-3.0-or-later (see `LICENSE`).
