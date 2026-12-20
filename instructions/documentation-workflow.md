# Documentation workflow

Three knowledge stores — do not mix them:

| Folder | Contains | Entry index |
|--------|----------|-------------|
| `documentation/` | How **OpenSH** works: architecture, crates, systems, data formats, values, usage. | `documentation/README.md` |
| `instructions/` | Rules for **how we work**. | `instructions/README.md` |

`notes/` holds research notes on the game data (`formats/`, `content/`, `data-layout.md`)
and real-world history (`history/`): only what the data files and history sources say.
`documentation/` does not cite it.

- **`documentation/` describes OpenSH as it is now**: its rules, values, code, the data it
  loads, its tests and its own choices. No dates, no "confirmed by", no "the user said", no
  history of how a value was reached (that lives in the commit log), and no comparison with
  another game. Value markers that describe the engine today stay (*data*, *reference*,
  *historical*, *tuning*, *ours*, *guess*; `provenance.md`), and open values are tracked in
  `documentation/open-values/`.
- **Document everything important as you go**, not at the end: each finding (a format
  detail, a data quirk, a count), decision, workaround or changed behaviour is written into
  the matching doc or instruction as soon as it is known, while the evidence is at hand.
  Context can be lost at any time (sessions end, get summarised); what is not written down
  is lost.
- Update `documentation/`, `instructions/`, `tools/README.md` and `mistakes.md` in the same
  change and commit as the code they relate to (this file is the rule's home).

## Layout of `documentation/`
- **Topic folders with indexes.** The tree is split into topic subfolders
  (`documentation/simulation/`, `rendering/`, `game/`, `ui/`, `campaign/`, each with
  subfolders where they grew). Every folder has a `README.md` that lists each file with what
  it covers and a "read when…" hint. Start at `documentation/README.md` and follow the
  indexes down; don't grep the whole tree first.
- **One topic per file, about 400 lines and 32 KB at most.** A file that grows past that, or starts a
  second topic, is split: into a subfolder named after the old file, with a `README.md`
  index (the old file's introduction) and one file per topic.
- **Paths.** Inside `documentation/`, backticked paths are relative to `documentation/`
  (`simulation/core.md`). Markdown links are always relative to the file. From code, cite repository-root paths (`documentation/rendering/ocean/README.md`) and
  the section heading in quotes (`"Wakes"`).

### Adding a file
1. Pick the folder by topic; read its `README.md` first: extend an existing file when the
   topic is already there.
2. Name it after the topic in lower-case words with hyphens (`periscope-raise.md`).
3. Register it in the folder's `README.md` in the same change: one row with the file, what
   it covers and when to read it. A new subfolder also gets a row in its parent's index.
4. Link to it from the places that rely on it, and run the name check on it (`naming.md`).

### Moving or splitting files
- Move with `git mv` so history follows. Then fix every reference to the old path, repo-wide
  (code comments, tools, instructions, documentation): point a reference that names a section at
  the section's new file, otherwise at the folder `README.md`. Check that no backticked or
  linked `.md` path is left dangling.
- Keep the move maps and helper scripts of a reorganisation in `tools/local/` (gitignored),
  never in the repository.

## Images
- Images we produce and keep (screenshots, page renders, crops, stills) are stored as
  **JPG** (quality ~90). Convert lossless images (PNG, BMP, TGA, TIFF) to JPG before saving
  them anywhere durable. Exception: transient headless render output used for pixel
  comparison stays lossless (PNG, under `src/target/` or `tools/local/`) while it is
  compared; keep only JPG copies afterwards.
- Images from the data are never committed (`assets.md`); screenshots stay outside the repo
  unless the user agrees.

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
4. Check the documented confidence levels against what the code now proves.
5. Run `python tools/name_check.py --all`.
6. Run the full suites (`python tools/test.py full`; `test-runs.md`) and record notable run
   times in `test-speed.md` and build times in `documentation/building.md`.
