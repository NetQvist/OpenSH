# Building

Requirements: stable Rust >= 1.95 (x86-64, MSVC on Windows), a Vulkan-capable GPU/driver,
Python 3 (repo tooling). Linux: the ALSA development package (`libasound2-dev` or
`alsa-lib-devel`) for sound output (`opensh-audio`'s default `device` feature).

```
cd src
cargo build --release
cargo run -p opensh -- --data <path to data root>
```

No game data is included. Point `--data` (or `OPENSH_DATA`) at a stock install or a mod
pack root. Mods go on top as layers: `--mod <dir>`
(repeatable, later wins; or `OPENSH_MODS`), each laid out like a root (`<dir>/data/...`) and
holding only the files it adds or replaces. A pack's optional mods (OAE, GWX) are chosen on the
options' "Mod options" page instead and laid on top of these at the next start
(`game/front-end.md`, "Mod options"). The data set is detected (stock, OAE, GWX or
unknown) and logged; OpenSH's per-profile settings are in `src/crates/opensh-app/profiles/`,
and a user can override them with `profiles/<id>.ini` next to the settings file.

## Environment variables
| Variable | Meaning |
|----------|---------|
| `OPENSH_DATA` | Data root for OpenSH (stock or a mod pack). |
| `OPENSH_MODS` | Optional mod layers over the base root, bottom to top (path list: `;`-separated on Windows, `:` elsewhere); used only when neither `--data` nor `--mod` is given. Read-only like the data. |
| `OPENSH_MOD_DOCS` | Optional: the mod packs' documents, checked by `tools/mod_docs_check.py`. Read-only; never copied into the repository. |
| `OPENSH_PROFILE` | Optional: force the data profile (`stock`, `oae`, `gwx`, `unknown`) instead of detecting it. |
| `OPENSH_FULL_DETAIL` | Optional: `1` runs every unit at full detail, also those nobody can perceive (`simulation/detail-levels.md`, "Detail levels"; comparisons and debugging). |
| `OPENSH_BUILD` | Optional: root for build output outside the repo (agents' target folders `<root>/<task>`, the commit check `<root>/check`); on the development machine a Dev Drive folder. Clean-up rules: `instructions/build-folders.md`. |
| `OPENSH_QUIET` | Optional: `1` is quiet mode for automated runs (also the `--quiet` flag): no visible window, no sound, no full screen (`opensh_core::quiet`). |
| `OPENSH_VFS_TRACE` | Optional debugging: part of a virtual path; every read of a matching file logs who reads it (a stack per read; `opensh-vfs`). |
| `OPENSH_BENCH_PHASES` | Optional: any value makes the game's load benchmark (`opensh/src/bench.rs`) print the heap and its peaks of each load phase. |
| `OPENSH_REQUIRE_DATA` | Optional, tests only: the data sets whose variables must be set (`1`/`all`, or `stock,oae,gwx`); a real-data test of a required set without its variable fails instead of skipping. `tools/test.py full` sets it (`instructions/testing.md`). |
| `OPENSH_DATA_OAE`, `OPENSH_DATA_GWX` | Optional extra data roots for real-data tests. |
| `OPENSH_GAME` | The game install a run uses: stock, OAE or GWX. Switch it per run. Read-only. |
| `OPENSH_FORBIDDEN_NAMES` | Forbidden terms for `tools/name_check.py`, run by hand before commits (private; `instructions/naming.md`). |
| `OPENSH_IMPORT_CAREERS` | Optional: folders (path-list) searched for careers in the stock format to import (its user-data folder, its `Careers` folder or one career's folder); the documents folder is searched too (`campaign/career-import.md`). Read only. |
| `OPENSH_CONFIG` | Optional: the game's settings file (default `%APPDATA%\OpenSH\settings.ini`, else `$XDG_CONFIG_HOME/opensh/settings.ini` or `~/.config/opensh/settings.ini`; `game/settings.md`, "Settings file"). Never inside the data or a game install. |

### Test-only variables
Read only by tests and the tools that run them (`instructions/test-speed.md`; `tools/soak.py`).

| Variable | Meaning |
|----------|---------|
| `OPENSH_SOAK_RUN` | `<set>:<year>:<seed>` of the career soak (`opensh/tests/stress_soak.rs`; default `stock:1940:1`). |
| `OPENSH_SOAK_MAX_DAYS`, `OPENSH_SOAK_STATION_HOURS` | The soak's stuck limit in simulated days (default 40) and the orders' hours on station (default the data's). |
| `OPENSH_SOAK_OUT`, `OPENSH_SOAK_DUMP` | A folder for the soak's summary; a file for the state's hash every simulated hour and the end save text (to compare two builds). |
| `OPENSH_SOAK_TRACE`, `OPENSH_SOAK_MAP` | Soak diagnostics: a trace of the run; a chart of the water round the base. |
| `OPENSH_SOAK_SAVE_AT`, `OPENSH_SOAK_SAVE_FILE` | Save the soak's state at an hour to a file; the file's per-tick cost breakdown is read back with the same file variable. |
| `OPENSH_CONVOY_SEEDS` | Number of seeds the convoy placement test tries (`opensh-campaign`). |
| `OPENSH_EFFECTS` | Comma-separated effect names the particle tests print (`opensh-assets`, `opensh-fxdata`). |
| `OPENSH_SURVEY` | Name filter for the interior survey test (`opensh-assets`). |
| `OPENSH_VERBOSE` | `1` lists every hit and item report in the shelling test (`opensh-sim`). |
| `OPENSH_GFX_SHOTS` | Any value: GPU tests write their frames as PPM under `tools/local/` (`opensh-render`). |
| `OPENSH_SEACAM_DUMP`, `OPENSH_UI_GPU_OUT`, `OPENSH_SHOT_TAG` | A folder for the sea camera's test frames; a folder for the interface's GPU test images; a tag added to the HUD test's image names. |

On Windows set them persistently with `setx NAME "value"`. No path in the repo may be
absolute (`instructions/paths.md`).

## Tests
Use the runner (`instructions/test-runs.md`), not bare `cargo test`:
```
python tools/test.py quick opensh-sim        # unit tests of the touched crates (no GPU)
python tools/test.py area tdc                # one real-data group (release)
python tools/test.py real-fast               # all real-data groups except the slow ones
```
Bare `cargo test -p` also builds the doctests, which the virus scanner may quarantine, and
`cargo test --workspace --release` relinks every binary with thin LTO. The runner uses
cargo-nextest when installed (`tools/README.md`). Real-data tests also use
`OPENSH_DATA_OAE` / `OPENSH_DATA_GWX` when set; relative roots are taken relative to `src/`
(e.g. `../assets/stock`). They run in release (`realtest`) because they read every file of
each set.

## Release build
`python tools/release.py` makes the archive of the binaries for the current platform.

Requirements: the ones above plus a clean git tree (only tracked changes count; `--allow-dirty`
overrides, the commit hash in the archive then may not match the files) and `OPENSH_FORBIDDEN_NAMES`
set (the script runs the name check first and fails with a message when the variable is missing).

```
python tools/release.py                    # opensh + opensh-viewer into dist/
python tools/release.py --with-inspect     # also opensh-inspect
python tools/release.py --skip-build       # package the binaries already in the target folder
```
Options: `--target-dir` (absolute; default `$OPENSH_BUILD/release`, else `src/target/release-build`),
`--out` (default `dist/`, gitignored), `--bins`, `--version` (default `[workspace.package]` version in
`src/Cargo.toml`).

The build is `cargo build --release --locked -p <package>` from `src/` with `CARGO_TARGET_DIR` set and
incremental compilation off. Local paths are kept out of the binaries: the repository root, the cargo
home, the rustup home, the target folder and the user's home are remapped with `--remap-path-prefix`
(appended to any flags already set in `CARGO_ENCODED_RUSTFLAGS`/`RUSTFLAGS`), and on Windows the
linker's PDB path is replaced by the bare file name.

The archive `opensh-<version>-<platform>.zip` (Windows) or `.tar.gz` holds one folder with the
binaries, `LICENSE`, `THIRD-PARTY-NOTICES.md` and a generated `README.txt` (what it is, `--data`,
the Vulkan need, the settings location, the commit and, for a public GitHub remote, the source
address); a `.sha256` file sits next to it. Game data is never included.

Checks before archiving (any hit fails the release and keeps the staged folder; terms are printed
masked): no file with a data extension, no forbidden term (`OPENSH_FORBIDDEN_NAMES`) in a file name or
in the binaries (ASCII and UTF-16LE, case-insensitive; abbreviations as whole tokens), no
repository path, home path or `$OPENSH_GAME` path in the binaries.

## Inspector
```
cargo run -p opensh-inspect -- --data ../assets/stock files --ext dat --dir data/Sea
cargo run -p opensh-inspect -- --data ../assets/stock scene <virtual path> --full
cargo run -p opensh-inspect -- --data ../assets/stock mesh <virtual path> --index 0 > ../tools/local/mesh.csv
cargo run -p opensh-inspect -- crop <screenshot.png> ../tools/local/crop.png --rect 50,330,480,170 --scale 2
```
Subcommands: `files`, `ini`, `records`, `scene`, `mesh` (a mesh's faces as CSV: positions, UVs and each face's material name), `tga`, `crop` (`--help` for each);
`scene --values` also prints each controller's property values or its keyframe keys (the
first few; `--keys` every key) and names each clip (`AnimationObject`). The
simulation's class values per unit: `cargo run --release -p opensh-sim --example units --
../assets/stock [filter]`.

## Main-thread stack
Windows gives a program's main thread a 1 MB stack (Linux: 8 MB). The game and the viewer
create the GPU device on the main thread, and in a debug build our own frames (`main`,
`shell::run`, `start_workers`) already fill most of 1 MB, so the D3D12 driver on NVIDIA
overflowed it while creating the device (`STATUS_STACK_OVERFLOW` with `--backend dx12`).
Their `build.rs` therefore links them with an 8 MB main-thread stack on Windows
(`/STACK` on MSVC, `--stack` on GNU); it applies to the binaries only, not to tests.

## Build speed
Tracked settings (every checkout):
- **Debug info** (`src/Cargo.toml`): dependencies are built without debug info, our crates
  with line tables only (`debug = "line-tables-only"`): panics and backtraces keep file and
  line, a debugger shows no local variables (set `debug = true` locally for a debugging
  session). On Windows the debug info goes to a `.pdb` next to each binary
  (`split-debuginfo` packed, the only mode there).
- **Linker** (`src/.cargo/config.toml`): `rust-lld.exe`, the LLVM linker in the Rust
  toolchain, for `x86_64-pc-windows-msvc` (also for the release build with thin LTO; the
  game runs and renders). Cargo reads it when run from `src/`. To fall back to the MSVC
  linker, override it in the local config: `[target.x86_64-pc-windows-msvc] linker =
  "link.exe"`.
- **One integration-test binary per crate** (`tests/it/main.rs`, a module per area;
  `instructions/testing.md`, "Layout"): a workspace unit run links 38 test binaries instead of
  119. Only `opensh/tests/real_memory.rs` and `opensh/tests/stress_soak.rs` are separate
  binaries (their own process, memory and time limits).
- **`realtest` profile** (real-data and stress tests): release without LTO, incremental.
- **The game crate unoptimised in dev** (`[profile.dev.package.opensh] opt-level = 0`): it
  is the largest crate and at the top of the graph, so every change in it rebuilds it alone;
  at `opt-level = 1` LLVM's passes and its crate-local ThinLTO were two thirds of that
  build. Its per-frame work is glue; the heavy code is in the optimised crates below it.

Dependency trimming (current state):
- Blocking on the GPU device request uses an own `block_on` in `opensh-render`
  (`std::task::Wake`, thread park), not `pollster`.
- `symphonia` keeps `ogg` and `vorbis` besides `mp3`: it is the Ogg Vorbis fallback for the
  few streams `lewton` refuses (`opensh-audio`, `pcm::decode_vorbis`). It is not a full
  replacement for `lewton`: it decodes every file but leaves the end padding untrimmed
  (`audio/vorbis-fallback.md`, "Vorbis decoder fallback").
- `rayon` (with `rayon-core`, `crossbeam-deque`, `crossbeam-epoch`, `either`) is the shared
  worker pool of `opensh_core::parallel`: persistent threads with scoped borrows, which our
  own code cannot give without `unsafe` (forbidden outside `opensh-memtrack`).
- `tracing-subscriber` (`env-filter`) stays. An own subscriber would drop about 10 of ~185
  crates (`regex-automata`, `regex-syntax`, `matchers`, `sharded-slab`, `thread_local`, ...) and
  saved about 12 % of the external-dependency build (3m38 vs 4m08, shared machine, ±30 %), less
  of a full build, with a different line format and no span context: not worth it.


Measured (16 cores, sccache, Dev Drive; the machine was shared with other builds
and a running game, so single runs vary by up to ±30 %: best or median of 2–4 runs).
`cargo test --workspace --no-run`, dev profile:

| Setup | Cold, empty cache | Cold, dependencies from sccache | Rebuild after a one-line change in opensh-sim / opensh-render | Link time, cold (sum over binaries / wall with a link running) | Target folder |
|---|---|---|---|---|---|
| Before: full debug info, MSVC linker, 119 integration-test binaries | 179 s | 97 s | 22 s / 23 s (median 31 s / 40 s) | 400–510 s / 72–76 s | 14 GB (17 GB after rebuilds) |
| Line tables only | 152 s | 91 s | 11 s / 10 s | 300 s / 59–75 s | 5–6 GB |
| … and rust-lld | | 88 s | 8 s / 7 s | 115 s / 38 s | 6 GB |
| … and one test binary per crate (all three) | 125 s | 88–92 s | 6.4 s / 5.4 s (median 7 s / 7 s) | 60 s / 32 s | 4–5 GB |
| Line tables and one binary per crate, MSVC linker | | 86 s | 7.3 s / 5.7 s (median 9 s / 7 s) | 104 s / 40 s | 4.6 GB |

In a rebuild after a one-line change, linking was 72 % of the build's unit time before
(218 of 302 s) and is about 30 % after; the rest is our crates' own compile time (the
`opensh` crate and its unit tests are the largest, ~20 s each cold).

Rebuild after a one-line change in the game crate (a line inserted near the top of a
large module, so the following code moves; best of three interleaved runs, bench lock
held, dependencies and the other crates built):

| Setup | Gate: `cargo build -p opensh`, `CARGO_INCREMENTAL=0` | Dev loop: incremental, the binary and the `it` test binary | Incremental, the binary only |
|---|---|---|---|
| Before: the game crate at `opt-level = 1` | 15.7 s | 17.1 s | 8.1 s |
| Rejected: `lto = "off"` for the whole dev profile | 12.1 s | 11.6 s | |
| Rejected: … and 256 codegen units for the game crate | 10.8 s | 11.6 s | |
| **The game crate at `opt-level = 0`** | **7.4 s** | **5.7 s** | **2.5 s** |

Where the time went before (`-Ztime-passes` on the game crate, gate): 18.8 s in all, of
which LLVM 12.4 s (its passes 4.9 s, the crate-local ThinLTO between codegen units 7.5 s),
the translation to LLVM IR 3.2 s, the front end about 5 s (type check 1.5 s, borrow check
1.7 s, metadata 2.0 s, collecting the instances 1.2 s). Incremental after a moved line: 10.3
s, of which ThinLTO 5.5 s and LLVM 3.2 s: the line tables change with every moved line, so
the functions after it are compiled again. Linking the binary is under 1 s. `lto = "off"`
for the dev profile cuts the ThinLTO of every crate, but slowed loading a mission in a dev
build by about 35 % (the optimised dependencies lose it too; `lto` cannot be set per
package), so it was rejected. Runtime cost of the unoptimised game crate (dev build,
`tools/load_bench.py`, three interleaved runs each): loading the first single mission
739 → 755 ms; the game crate's own per-frame work up by under 0.1 ms (world 0.011 →
0.044 ms, land 0.002 → 0.005 ms, the rest unchanged); a 600 s headless run and the game
crate's unit and `it` tests unchanged (within noise). What remains of a gate rebuild is
mostly the front end (about 5 s), which only a smaller crate would cut.

To look into a crate's compile time on the stable toolchain without installing nightly:
`RUSTC_BOOTSTRAP=1 cargo rustc -p <crate> --lib -- -Ztime-passes` in a scratch target
folder (the variable unlocks the nightly flags; never set it in a tracked config), and
`cargo build --timings` for the units.

`realtest`, after a one-line change in opensh-sim: all test binaries 52–80 s without
incremental, 6–10 s with; one `area`-sized build (`-p opensh --test it`) 24–46 s → 3–5 s;
`-p opensh-sim --test it real_tdc` 27 s → 2.3 s. Run time of 13 simulation real-data tests:
63 s either way (sum of per-test best of two). Without incremental, one binary per crate
rebuilds slower in release (one large crate instead of many small ones in parallel); with
it, faster. A release build of the game (thin LTO) takes about 2 minutes from cached
dependencies.

### Test run time
Tracked settings (`src/.config/nextest.toml`; how to write fast tests:
`instructions/test-speed.md`, "Keep real-data tests fast"):
- **10 real-data tests at once** (the `real-data` group; was 6): the tests are CPU-bound and
  small in memory (at least 7 GB of 32 GB stayed free in a full run).
- **Longest first** (`priority`): the long simulations start at once instead of last.
- **Stress tests nearly alone** (`threads-required` 15 of 16, group `@global`): they assert
  wall-clock budgets and failed beside 10 other tests.
- **Surveys in parallel** inside a test: `opensh_testkit::par_sets` (the three data sets on
  threads of their own) and `par_map` (files, missions, seeds on all cores); geometry-only
  unit loads where textures are not checked.

Measured (`realtest`, three data sets, machine shared with other builds):

| Run | Before | After |
|---|---|---|
| `real-fast` | 187 s wall, 191 tests, 979 s of tests | 64 s wall, 188 tests (3 more over 30 s moved to the slow list) |
| `real-full` (every ignored test) | 545 s wall, 226 tests | 355 s wall = the longest test (opensh-sim's tanker fire, 355 s) |

nextest runs each test in a process of its own: a per-process cache (`opensh_testkit::shared`,
`data_sets()`) saves nothing there (indexing a set costs 0.1–0.3 s, about 10 % of the
real-fast test time); running a crate's tests in one process with `cargo test` shares it but
loses nextest's scheduling across binaries.

Optional, per machine:
- **Compile cache:** `sccache` (`cargo install --locked --no-default-features sccache`: local
  disk only, no remote backends) as the rustc wrapper, set in a gitignored
  `.cargo/config.toml` at the repo root (`[build] rustc-wrapper = "sccache"`). Its cache
  folder and size cap go in sccache's own config file. It shares compiled crates between
  target folders; incremental crates (our own, in dev builds) are not cached. sccache refuses
  an explicit `CARGO_INCREMENTAL=1` (leave it unset for the profile's default, or set
  `SCCACHE_ALLOW_INCREMENTAL=1`).
- **Dev Drive:** build output on a Windows Dev Drive (`OPENSH_BUILD`) keeps antivirus
  scanning asynchronous. Without one, a Defender exclusion for the build folders helps; scan
  release binaries on demand.
- **Dependency audit:** `cargo-audit` (RustSec advisories), run by `python tools/test.py
  audit` and at the end of `full`.
