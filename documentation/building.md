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
pack root (`decisions/0003-data-roots-and-mods.md`). Mods go on top as layers: `--mod <dir>`
(repeatable, later wins; or `OPENSH_MODS`), each laid out like a root (`<dir>/data/...`) and
holding only the files it adds or replaces. The data set is detected (stock, OAE, GWX or
unknown) and logged; OpenSH's per-profile settings are in `src/crates/opensh-app/profiles/`,
and a user can override them with `profiles/<id>.ini` next to the settings file
(`decisions/0019-data-profiles.md`).

## Environment variables
| Variable | Meaning |
|----------|---------|
| `OPENSH_DATA` | Data root for OpenSH (stock or a mod pack). |
| `OPENSH_MODS` | Optional mod layers over the base root, bottom to top (path list: `;`-separated on Windows, `:` elsewhere); used only when neither `--data` nor `--mod` is given (`decisions/0019-data-profiles.md`). Read-only like the data. |
| `OPENSH_MOD_DOCS` | Optional: the audited clean-room rewrites of the mod packs' documentation (`decisions/0020-audited-mod-pack-documentation.md`, register `notes/mod-docs/README.md`). Read-only; never copied into the repository. |
| `OPENSH_PROFILE` | Optional: force the data profile (`stock`, `oae`, `gwx`, `unknown`) instead of detecting it (ADR 0019). |
| `OPENSH_BUILD` | Optional: root for build output outside the repo (agents' target folders `<root>/<task>`, the commit check `<root>/check`); on the owner's machine a Dev Drive folder. Clean-up rules: `instructions/build-folders.md`. |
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

## Build speed (optional, per machine)
- **Compile cache:** `sccache` (`cargo install --locked --no-default-features sccache`: local
  disk only, no remote backends) as the rustc wrapper, set in a gitignored
  `.cargo/config.toml` at the repo root (`[build] rustc-wrapper = "sccache"`). Its cache
  folder and size cap go in sccache's own config file. It shares compiled crates between
  target folders; incremental crates (our own, in dev builds) are not cached.
- **Dev Drive:** build output on a Windows Dev Drive (`OPENSH_BUILD`) keeps antivirus
  scanning asynchronous. Without one, a Defender exclusion for the build folders helps; scan
  release binaries on demand.
- **Dependency audit:** `cargo-audit` (RustSec advisories), run by `python tools/test.py
  audit` and at the end of `full`.
