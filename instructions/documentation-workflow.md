# Documentation workflow

Four knowledge stores — do not mix them:

| Folder | Contains | Entry index |
|--------|----------|-------------|
| `notes/` | Facts about the **original** engine and data (clean-room findings). | `notes/README.md` |
| `documentation/` | How **OpenSH** works: architecture, crates, usage. | `documentation/README.md` |
| `documentation/decisions/` | Why we chose things (ADRs). | `documentation/decisions/README.md` |
| `instructions/` | Rules for **how we work**. | `instructions/README.md` |

- Format knowledge lives only in `notes/formats/` (`format-analysis.md`); `documentation/`
  links to the note instead of repeating layouts.
- Every note states provenance and confidence (`provenance.md`).
- **`documentation/` describes the engine as it is now**: no dates, no "confirmed by",
  no "the observer said", no history of how a value was reached. Who observed or confirmed
  what, and when, belongs in `notes/` (cite the note's file if the reader needs the
  evidence). Value-status tags that describe the engine today stay (*data*, *guess*,
  *our choice*, *fitted*), and open values are tracked in `documentation/open-values/`.
- **Document everything important as you go**, not at the end: each finding (a format
  detail, a data quirk, a count that confirms or contradicts a note), decision, workaround
  or changed behaviour is written into the matching note/doc/instruction as soon as it is
  known, while the evidence is at hand. Context can be lost at any time (sessions end, get
  summarised); what is not written down is lost.
- Update `documentation/`, `notes/`, `instructions/`, `tools/README.md` and `mistakes.md` in
  the same change and commit as the code they relate to (this file is the rule's home).
- Non-trivial design choices get a new ADR in `documentation/decisions/` (next free number);
  superseded ADRs are marked, not rewritten.

## Layout of `documentation/` and `notes/`
- **Topic folders with indexes.** Both trees are split into topic subfolders
  (`documentation/simulation/`, `rendering/`, `game/`, `ui/`, `campaign/`; `notes/formats/`,
  `content/`, `observed/`, `manual/`, `history/`, each with subfolders where they grew).
  Every folder has a `README.md` that lists each file with what it covers and a "read
  when…" hint. Start at `documentation/README.md` or `notes/README.md` and follow the
  indexes down; don't grep the whole tree first.
- **Where in `notes/`:** the top-level folder is the **source** of the knowledge (bytes,
  data contents, observation, manual, history; `notes/README.md`), which decides how far a
  value can be trusted (`provenance.md`). Put a finding under the folder of its source, not
  of its subject.
- **One topic per file, about 400 lines and 32 KB at most.** A file that grows past that, or starts a
  second topic, is split: into a subfolder named after the old file, with a `README.md`
  index (the old file's introduction) and one file per topic.
- **Paths.** Inside `documentation/`, backticked paths are relative to `documentation/`
  (`simulation/core.md`); in `notes/`, relative to the note's folder or written from the
  repository root (`notes/formats/dat/README.md`). Markdown links are always relative to
  the file. From code, cite repository-root paths (`documentation/rendering/ocean/README.md`) and
  the section heading in quotes (`"Wakes"`).

### Adding a file
1. Pick the folder by topic (`documentation/`) or by source (`notes/`); read its
   `README.md` first: extend an existing file when the topic is already there.
2. Name it after the topic in lower-case words with hyphens (`periscope-raise.md`); format
   notes are named after the extension (`notes/formats/<ext>.md`, template
   `notes/formats/_template.md`).
3. Register it in the folder's `README.md` in the same change: one row with the file, what
   it covers and when to read it. A new subfolder also gets a row in its parent's index.
4. Link to it from the places that rely on it, and run the name check on it (`naming.md`).

### Moving or splitting files
- Move with `git mv` so history follows. Then fix every reference to the old path, repo-wide
  (code comments, tools, instructions, both trees): point a reference that names a section at
  the section's new file, otherwise at the folder `README.md`. Check that no backticked or
  linked `.md` path is left dangling.
- Keep the move maps and helper scripts of a reorganisation in `tools/local/` (gitignored),
  never in the repository.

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
2. Run `python tools/doc_check.py` (indexes, the 400-line and 32 KB caps, dangling paths,
   dates in `documentation/`) and fix what it reports.
3. Re-read `mistakes.md`; migrate patterns into instructions and prune.
4. Check notes' confidence levels against what the code now proves.
5. Run `python tools/name_check.py --all`.
6. Run the full suites (`python tools/test.py full`; `test-runs.md`) and record notable run
   times in `test-speed.md` and build times in `documentation/building.md`.
