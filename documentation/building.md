# Building

Requirements: stable Rust >= 1.95 (x86-64, MSVC on Windows), a Vulkan-capable GPU/driver,
Python 3 (repo tooling and hooks). Linux: the ALSA development package (`libasound2-dev` or
`alsa-lib-devel`) for sound output (`opensh-audio`'s default `device` feature).

After cloning: `git config core.hooksPath tools/git-hooks` (see `tools/README.md`).

```
cd src
cargo build --release
cargo run -p opensh -- --data <path to data root>
```

No game data is included. Point `--data` (or `OPENSH_DATA`) at an original install or a mod
pack root (`decisions/0003-data-roots-and-mods.md`).

## Environment variables
| Variable | Meaning |
|----------|---------|
| `OPENSH_DATA` | Data root for OpenSH (stock or a mod pack). |
| `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` | Optional extra data roots for real-data tests. |
| `OPENSH_GAME` | The original game install currently being observed: stock, OAE or GWX. Switch it per run. Black-box observation only, read-only. |
| `OPENSH_CONFIG` | Optional: the game's settings file (default `%APPDATA%\OpenSH\settings.ini`, else `$XDG_CONFIG_HOME/opensh/settings.ini` or `~/.config/opensh/settings.ini`; `game.md`, "Settings file"). Never inside the data or the original install. |
| `OPENSH_FORBIDDEN_NAMES` | Forbidden terms for `tools/name_check.py` (private; see `instructions/naming.md`). |
| `OPENSH_PROTECTED` | Optional extra read-only roots for the guard hook (`;`-separated on Windows). |

On Windows set them persistently with `setx NAME "value"`. No path in the repo may be
absolute (`instructions/paths.md`).

## Tests
```
cargo test                                   # fixture tests (no game data needed)
OPENSH_DATA=<data root> cargo test --release -- --ignored --nocapture   # real-data tests
```
Real-data tests also use `OPENSH_DATA_OAE` / `OPENSH_DATA_GWX` when set; relative roots are
taken relative to `src/` (e.g. `../assets/stock`). Use `--release`: they read every file of
each set.

## Inspector
```
cargo run -p opensh-inspect -- --data ../assets/stock files --ext dat --dir data/Sea
cargo run -p opensh-inspect -- --data ../assets/stock scene <virtual path> --full
cargo run -p opensh-inspect -- crop <screenshot.png> ../tools/local/crop.png --rect 50,330,480,170 --scale 2
```
Subcommands: `files`, `ini`, `records`, `scene`, `tga`, `crop` (`--help` for each). The
simulation's class values per unit: `cargo run --release -p opensh-sim --example units --
../assets/stock [filter]`. Run it through
`cargo run`: the guard hook refuses other programs given a path below `assets/`.
