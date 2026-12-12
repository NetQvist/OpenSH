# Original install (black-box observation)

The user has a working original install for black-box observation. Its location is given
by the environment variable **`OPENSH_GAME`** (set as a persistent user variable). The
path contains the forbidden name: refer to it only as `$OPENSH_GAME` / `$env:OPENSH_GAME`
and never write the literal path into tracked files, commit messages or notes.
`OPENSH_GAME` points at the install used for the current run. Switch it between a stock, an
OAE and a GWX install as needed (`setx OPENSH_GAME "<install>"`, then restart the shell or
session); record in each note which data set the observation came from (stock / OAE / GWX).
The guard hook protects `$OPENSH_GAME`, reading the persistent Windows user variable from
the registry if the session started before it was set.

## Contents
- Currently: the stock game, plus one third-party compatibility fix (a graphics-hook DLL with its own
  config) that makes it run on Windows 11. Its name is banned like the game's
  (`instructions/naming.md`); call it "the compatibility fix".

## Allowed
- Launching the game, playing it, screenshots, video, timing measurements.
- Reading logs and save/config files **the game itself writes**, as observable output.
- Reading the install's `data/` files, the same as `assets/stock`.

## Forbidden
- Any analysis of executables or DLLs (the game's or the compatibility fix's): no disassembly,
  debuggers, memory reading/scanning, API tracing, or graphics-capture tools that dump shaders
  or command streams from the original.
- Reading the compatibility fix's config, docs or logs (they may describe internals).
- Modifying the install. It is protected by the asset guard hook (`$OPENSH_GAME`). If a setting must change, ask the user to change it.

## Recording observations
Notes from observation go in `notes/` with provenance "observed in original (YYYY-MM-DD)" or
"user observation (YYYY-MM-DD)". Screenshots used as references are stored outside the repo
unless the user agrees to commit them.

Observations by an agent playing the original stock game (cited only as "observed by an
agent playing the original stock game (YYYY-MM-DD)") are the reference for timings and
behaviour: fit the simulation to them, and never explain a measured time away (as screenshot
spacing, say) or let a guess, a historical value or a recollection override it. Where they
are silent, the usual precedence applies.

Screenshot workflow: `cp` the screenshots out of `$OPENSH_GAME` into a temporary folder (the
scratchpad or `tools/local/analysis/`; scripts may not read protected paths directly),
convert them to **JPG** (~90, with the `tools/local/venv` Python) into the gitignored
`tools/local/observations/<YYYY-MM-DD>/<topic>/`, drop the game prefix from file names (keep
the timestamp), then delete the temporary copy. Notes go in `notes/observed/` and cite
screenshots by folder and timestamp. Record the install state (stock + compatibility fix,
resolution) in the note.
