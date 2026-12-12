# Documentation workflow

Four knowledge stores — do not mix them:

| Folder | Contains | Example |
|--------|----------|---------|
| `notes/` | Facts about the **original** engine and data (clean-room findings). | `notes/formats/dat.md` |
| `documentation/` | How **OpenSH** works: architecture, crates, usage. | `documentation/architecture.md` |
| `documentation/decisions/` | Why we chose things (ADRs). | `0003-data-roots-and-mods.md` |
| `instructions/` | Rules for **how we work**. | `instructions/git.md` |

- One topic per file; `instructions/`, `documentation/` (and `decisions/`), `notes/` (and
  `formats/`) and `tools/` each have a `README.md` index listing every file.
- Format knowledge lives only in `notes/formats/<ext>.md` (`format-analysis.md`).
  `documentation/` links to the note instead of repeating layouts.
- Every note states provenance and confidence (`provenance.md`).
- **Document everything important as you go**, not at the end: each finding (a format
  detail, a data quirk, a count that confirms or contradicts a note), decision, workaround
  or changed behaviour is written into the matching note/doc/instruction as soon as it is
  known, while the evidence is at hand. Context can be lost at any time (sessions end, get
  summarised); what is not written down is lost.
- Update `documentation/`, `notes/`, `instructions/`, `tools/README.md` and `mistakes.md` in
  the same commit as the code they relate to.
- Non-trivial design choices get a new ADR in `documentation/decisions/` (next free number);
  superseded ADRs are marked, not rewritten.

## Images
- Images we produce and keep (screenshots, page renders, crops, observations) are stored as
  **JPG** (quality ~90). Convert lossless images (PNG, BMP, TGA, TIFF) to JPG before saving
  them anywhere durable. Exception: transient headless render output used for pixel
  comparison stays lossless (PNG, under `src/target/` or `tools/local/`) while it is
  compared; keep only JPG copies afterwards.
- Images from the original are never committed (`assets.md`); screenshots of it stay outside
  the repo unless the user agrees (`original-install.md`).

## mistakes.md
- Log each mistake (what/cause/fix) in the format given in its header. When a mistake reveals
  a reusable rule, add it to an instruction file and remove the entry. Leave no history of
  removed entries in the file (the commit message records the migration); never delete the
  file or change its format.

## Milestone review
At the end of every milestone (an item in `documentation/status.md` finished):
1. Update `documentation/status.md`.
2. Check every `README.md` index matches its folder.
3. Re-read `mistakes.md`; migrate patterns into instructions and prune.
4. Check notes' confidence levels against what the code now proves.
5. Run `python tools/name_check.py --all` and `python tools/claude-hooks/test_guard_assets.py`.
6. Run the full test suites and record notable timings (`testing.md`).
