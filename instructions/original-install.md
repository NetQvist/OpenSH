# Original install (black-box observation)

The user has a working original install for black-box observation. Its location is given
by the environment variable **`OPENSH_GAME`** (set as a persistent user variable). The
path contains the forbidden name: refer to it only as `$OPENSH_GAME` / `$env:OPENSH_GAME`
and never write the literal path anywhere (`naming.md`).
`OPENSH_GAME` points at the install used for the current run. Switch it between a stock, an
OAE and a GWX install as needed (`setx OPENSH_GAME "<install>"`, then restart the shell or
session). The install is read-only (`assets.md`).

## Contents
- Currently: the stock game from the publisher's own store, a DRM-free copy whose `data/` is
  the original data and can be read like `assets/stock`. It has no third-party additions.
- An earlier install (the stock game from another store) carried a third-party compatibility
  fix (a graphics-hook DLL with its own config) to run on Windows 11. Its name is banned like
  the game's (`naming.md`); call it "the compatibility fix". If the current install does not
  start without it, ask the user to add it; never copy it in yourself.

## Allowed
- Launching the game, playing it, screenshots, video, timing measurements.
- Reading logs and save/config files **the game itself writes**, as observable output.
- Reading the install's `data/` files, the same as `assets/stock`.

## Forbidden
- Any analysis of executables or DLLs (the game's or the compatibility fix's): no disassembly,
  debuggers, memory reading/scanning, API tracing, or graphics-capture tools that dump shaders
  or command streams from the original.
- Reading the compatibility fix's config, docs or logs (they may describe internals).
- Modifying the install: it is strictly read-only like `assets/` (`assets.md`). If a setting
  must change, ask the user to change it.

## Recording observations
- Notes go in `notes/observed/`, with the provenance, data set and install state given in
  `provenance.md`. Agent observations of the stock game are the reference for timings
  (`provenance.md`, "Value precedence").
- Screenshots used as references are stored outside the repo unless the user agrees to
  commit them.
- Screenshot workflow: `cp` the screenshots out of `$OPENSH_GAME` into a temporary folder (the
  scratchpad or `tools/local/analysis/`; never convert or write inside the install),
  convert them to **JPG** (~90, with the `tools/local/venv` Python) into the gitignored
  `tools/local/observations/<YYYY-MM-DD>/<topic>/`, drop the game prefix from file names (keep
  the timestamp), then delete the temporary copy. Notes cite screenshots by folder and
  timestamp.
