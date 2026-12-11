# 0003 — Data roots and mod support

**Status:** Accepted (2026-12-11).

**Context:** Three data sets: stock, and two mod packs (OAE, GWX) shipped as complete installs
with the mod applied.

**Decision:**
1. The engine must support stock, OAE and GWX. **Stock is the initial target.**
2. A data set is selected with `--data` (or `OPENSH_DATA`) pointing at its root; each root runs
   as-is.
3. User-supplied mods are supported later as VFS overlays: an ordered list of directories
   layered over the root (later wins), like OpenMW's `data=` lines. Originals are never modified.
4. OAE/GWX data is used as research material before they are playable (it reveals format
   variants beyond stock).

**Definition:** a *data root* is the folder that contains the game's `data/` directory (e.g.
`assets/stock`). `--data` takes precedence over `OPENSH_DATA`; there is no default.

**Consequences:** `opensh-vfs` needs case-insensitive lookup and ordered overlays from the start.
