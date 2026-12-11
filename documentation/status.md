# Status

## Done
- Repository, instructions, docs/notes structure (`instructions/`, `documentation/`,
  `notes/`, `tools/`, `mistakes.md`), GPL-3.0-or-later licence.
- Cargo workspace with the `opensh` skeleton binary (prints its data root).
- Tooling: guard hook for read-only data, forbidden-name checker + git hooks, CI on GitHub, decision records 0001–0005.
- Research data: data files and stock manuals only.
- Original install available for black-box observation via `OPENSH_GAME`.
- Background research (2026-12-11): gameplay overview from public pages (ADR 0007,
  `notes/game-overview.md`) and paraphrased notes from the stock manuals (`notes/manual/`).

## Next
0. Workspace layout per ADR 0006 (layered libraries, game, viewer and inspector; headless
   screenshots). Create crates as they are needed.
1. Survey data formats (notes/formats).
2. `opensh-vfs`: data root + case-insensitive lookup.
3. wgpu window with Vulkan backend.
4. First parsers: `.tga`, `.cfg`, then the main `.dat` model/scene container.
